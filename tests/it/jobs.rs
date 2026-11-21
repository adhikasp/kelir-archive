//! Scheduled runs: `kelir run --name --single-flight` against the real binary
//! and the scripted mock provider. Every process goes through `Sandbox`'s Drop
//! guard, every test asserts no child is left, and SPAWN_CAP bounds the file.

#![allow(clippy::pedantic, clippy::nursery)]

use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::support::*;
use serde_json::{Value, json};

const SPAWN_CAP: usize = 80;
static SPAWNS: AtomicUsize = AtomicUsize::new(0);

fn count_spawn() {
    let n = SPAWNS.fetch_add(1, Ordering::SeqCst) + 1;
    assert!(n <= SPAWN_CAP, "runaway: {n} processes spawned");
}

fn text(answer: &str) -> Reply {
    Reply::Sse(sse(&text_turn(answer, 0)))
}

async fn kelir(sb: &Sandbox, mock: &Mock, args: &[&str], env: &[(&str, &str)]) -> Output {
    count_spawn();
    sb.kelir(&mock.base_url(), args, env).await
}

async fn start(
    sb: &Sandbox,
    mock: &Mock,
    args: &[&str],
    env: &[(&str, &str)],
) -> tokio::process::Child {
    count_spawn();
    let mut command = tokio::process::Command::from(sb.kelir_command(&mock.base_url()));
    command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for (key, value) in env {
        command.env(key, value);
    }
    sb.guard.spawn(&mut command).await.expect("spawn kelir")
}

async fn finish(child: tokio::process::Child) -> Output {
    let output = tokio::time::timeout(Duration::from_secs(60), child.wait_with_output())
        .await
        .expect("kelir did not finish")
        .expect("wait");
    Output {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

async fn until(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn status(sb: &Sandbox, name: &str) -> Value {
    let path = sb.state.join("names").join(format!("{name}.status.json"));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("no STATUS for {name}: {error}"));
    serde_json::from_str(&text).unwrap()
}

fn of_type<'a>(log: &'a [Value], kind: &str) -> Vec<&'a Value> {
    log.iter().filter(|event| event["type"] == kind).collect()
}

async fn clean(sb: &Sandbox) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while sb.guard.active() > 0 {
        assert!(
            Instant::now() < deadline,
            "{} process(es) still alive",
            sb.guard.active()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A named single-flight run uses one session, writes STATUS, and reports the
/// answer on stdout. A second run resumes the same session with a `from: job`
/// task.
#[tokio::test]
async fn named_single_flight_runs_resume_one_session_and_write_status() {
    let mock = Mock::start(vec![text("first answer"), text("second answer")]).await;
    let sb = Sandbox::new("");
    let first = kelir(
        &sb,
        &mock,
        &["run", "--name", "nightly", "--single-flight", "task one"],
        &[],
    )
    .await;
    assert_eq!(first.code, 0, "{}", first.stderr);
    assert!(first.stdout.contains("first answer"));
    let first_status = status(&sb, "nightly");
    assert_eq!(first_status["name"], "nightly");
    assert_eq!(first_status["outcome"], "done");
    assert_eq!(first_status["exit_code"], 0);

    let second = kelir(
        &sb,
        &mock,
        &["run", "--name", "nightly", "--single-flight", "task two"],
        &[],
    )
    .await;
    assert_eq!(second.code, 0, "{}", second.stderr);
    let id = sb.only_session();
    let log = sb.log(&id);
    assert_eq!(of_type(&log, "session_started").len(), 1);
    assert_eq!(of_type(&log, "resumed").len(), 1);
    let users = of_type(&log, "user");
    assert_eq!(users.len(), 2);
    assert_eq!(users[0]["from"], "cli");
    assert_eq!(users[1]["from"], "job");
    assert_eq!(users[1]["text"], "task two");

    let now = status(&sb, "nightly");
    assert_eq!(now["name"], "nightly");
    assert_eq!(now["session"], id.as_str());
    assert_eq!(now["outcome"], "done");
    assert_eq!(now["steps"], 1);
    assert_eq!(now["answer"], "second answer");
    assert!(now["tokens"]["prompt"].as_u64().unwrap() > 0);
    assert!(now.get("cost_usd").is_none());
    assert!(!sb.state.join("names").join("nightly.lock").exists());

    let ls = kelir(&sb, &mock, &["sessions", "ls", "--json"], &[]).await;
    let rows: Vec<Value> = serde_json::from_str(ls.stdout.trim()).unwrap();
    assert_eq!(rows[0]["outcome"], "done");
    let table = kelir(&sb, &mock, &["sessions", "ls"], &[]).await;
    assert!(table.stdout.contains("OUTCOME") && table.stdout.contains("done"));
    clean(&sb).await;
}

/// Two concurrent single-flight runs: one wins, the other exits 75 and leaves
/// a `skipped` STATUS naming the holder.
#[tokio::test]
async fn two_concurrent_runs_exit_75_for_the_loser() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let mock = Mock::start(vec![Reply::Gated(gate.clone(), sse(&text_turn("slow", 0)))]).await;
    let sb = Sandbox::new("");
    let holder = start(
        &sb,
        &mock,
        &["run", "--name", "racy", "--single-flight", "hold"],
        &[],
    )
    .await;
    until("the first request", || mock.request_count() >= 1).await;
    let loser = kelir(
        &sb,
        &mock,
        &["run", "--name", "racy", "--single-flight", "second"],
        &[],
    )
    .await;
    assert_eq!(loser.code, 75, "{}", loser.stderr);
    assert!(loser.stderr.contains("skipped: another run is in flight"));
    let outcome = status(&sb, "racy");
    assert_eq!(outcome["outcome"], "skipped");
    assert_eq!(outcome["exit_code"], 75);
    assert!(outcome["error"].as_str().unwrap().contains("in flight"));
    assert_eq!(mock.request_count(), 1, "no second turn started");
    gate.notify_one();
    assert_eq!(finish(holder).await.code, 0);
    clean(&sb).await;
}

/// A killed holder's lock is taken over by the next run.
#[tokio::test]
async fn a_killed_holders_lock_is_taken_over() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let mock = Mock::start(vec![
        Reply::Gated(gate.clone(), sse(&text_turn("slow", 0))),
        text("after takeover"),
    ])
    .await;
    let sb = Sandbox::new("");
    let mut holder = start(
        &sb,
        &mock,
        &["run", "--name", "victim", "--single-flight", "hold"],
        &[],
    )
    .await;
    until("the holder's request", || mock.request_count() >= 1).await;
    let lock = sb.state.join("names").join("victim.lock");
    assert!(lock.exists());
    let old: Value = serde_json::from_str(&std::fs::read_to_string(&lock).unwrap()).unwrap();
    let mut dead = old;
    dead["pid"] = json!(u32::MAX - 1);
    dead["start"] = json!(1);
    std::fs::write(&lock, serde_json::to_string(&dead).unwrap()).unwrap();
    holder.start_kill().unwrap();
    let _ = finish(holder).await;
    // A lock younger than FRESH is never taken over, however dead its pid.
    tokio::time::sleep(Duration::from_secs(2)).await;

    let next = kelir(
        &sb,
        &mock,
        &["run", "--name", "victim", "--single-flight", "go"],
        &[],
    )
    .await;
    assert_eq!(next.code, 0, "{}", next.stderr);
    assert_eq!(status(&sb, "victim")["outcome"], "done");
    clean(&sb).await;
}

/// A hung provider must not hang forever: `--timeout` stops the turn, writes a
/// `timeout` STATUS and exits 124.
#[tokio::test]
async fn timeout_of_a_hung_request_exits_124_and_writes_status() {
    let gate = Arc::new(tokio::sync::Notify::new());
    let mock = Mock::start(vec![Reply::Gated(gate.clone(), sse(&text_turn("late", 0)))]).await;
    let sb = Sandbox::new("");
    let out = kelir(
        &sb,
        &mock,
        &[
            "run",
            "--name",
            "hanging",
            "--single-flight",
            "--timeout",
            "2s",
            "do it",
        ],
        &[],
    )
    .await;
    assert_eq!(out.code, 124, "{}", out.stderr);
    let outcome = status(&sb, "hanging");
    assert_eq!(outcome["outcome"], "timeout");
    assert_eq!(outcome["exit_code"], 124);
    assert!(outcome["error"].as_str().unwrap().contains("timeout"));
    assert!(!sb.state.join("names").join("hanging.lock").exists());
    gate.notify_one();
    clean(&sb).await;
}

/// `--task-file` reads the task from a file; `--max-steps` caps the turn.
#[tokio::test]
async fn task_file_and_max_steps_are_honoured() {
    let mock = Mock::start(vec![text("finished")]).await;
    let sb = Sandbox::new("");
    let file = sb.cwd.join("task.txt");
    std::fs::write(&file, "from the file").unwrap();
    let out = kelir(
        &sb,
        &mock,
        &[
            "run",
            "--name",
            "filed",
            "--single-flight",
            "--task-file",
            &fwd(&file),
            "--max-steps",
            "1",
        ],
        &[],
    )
    .await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let id = sb.only_session();
    let log = sb.log(&id);
    let users = of_type(&log, "user");
    assert_eq!(users[0]["text"], "from the file");
    assert_eq!(status(&sb, "filed")["outcome"], "paused");
    clean(&sb).await;
}

/// `--fresh` starts a new session and carries the old one's answer over.
#[tokio::test]
async fn fresh_rebinds_the_name_and_carries_the_old_answer() {
    let mock = Mock::start(vec![text("old answer"), text("new answer")]).await;
    let sb = Sandbox::new("");
    let one = kelir(
        &sb,
        &mock,
        &["run", "--name", "weekly", "--single-flight", "first"],
        &[],
    )
    .await;
    assert_eq!(one.code, 0, "{}", one.stderr);
    let old_id = sb.only_session();
    let two = kelir(
        &sb,
        &mock,
        &[
            "run",
            "--name",
            "weekly",
            "--single-flight",
            "--fresh",
            "second",
        ],
        &[],
    )
    .await;
    assert_eq!(two.code, 0, "{}", two.stderr);
    assert_eq!(sb.session_ids().len(), 2);
    let new_id: String = serde_json::from_str::<Value>(
        &std::fs::read_to_string(sb.state.join("names").join("weekly")).unwrap(),
    )
    .unwrap()["session"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(new_id, old_id);
    let log = sb.log(&new_id);
    let carries: Vec<&Value> = of_type(&log, "source")
        .into_iter()
        .filter(|source| source["kind"] == "carry")
        .collect();
    assert_eq!(carries.len(), 1);
    assert!(carries[0]["text"].as_str().unwrap().contains("old answer"));
    assert_eq!(status(&sb, "weekly")["session"], new_id.as_str());
    clean(&sb).await;
}

/// Every resumed session announces a changed date, not only scheduled runs.
#[tokio::test]
async fn every_resumed_session_announces_the_new_date() {
    let today = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Iso8601::DATE)
        .expect("today");
    let tomorrow = (time::OffsetDateTime::now_utc() + time::Duration::days(1))
        .format(&time::format_description::well_known::Iso8601::DATE)
        .expect("tomorrow");
    let mock = Mock::start(vec![
        text("day one"),
        text("day two"),
        text("day two again"),
    ])
    .await;
    let sb = Sandbox::new("");
    let run = |day: &str| {
        let (sb, mock, day) = (&sb, &mock, day.to_string());
        async move {
            kelir(
                sb,
                mock,
                &["run", "--name", "daily", "task"],
                &[("KELIR_TODAY", &day)],
            )
            .await
        }
    };
    assert_eq!(run(&today).await.code, 0);
    let id = sb.only_session();
    assert_eq!(run(&tomorrow).await.code, 0);
    assert_eq!(run(&tomorrow).await.code, 0);
    let log = sb.log(&id);
    let clocks: Vec<&Value> = of_type(&log, "source")
        .into_iter()
        .filter(|source| source["kind"] == "clock")
        .collect();
    assert_eq!(clocks.len(), 1, "announced once for the new day");
    assert_eq!(clocks[0]["name"], tomorrow);
    clean(&sb).await;
}

/// STATUS and lock files share `names/` with bindings but are not names: they
/// must not warn in `sessions ls` or be usable as a `--name` that clobbers them.
#[tokio::test]
async fn status_and_lock_files_are_not_name_bindings() {
    let mock = Mock::start(vec![text("real answer")]).await;
    let sb = Sandbox::new("");
    let run = kelir(
        &sb,
        &mock,
        &["run", "--name", "victim", "--single-flight", "real run"],
        &[],
    )
    .await;
    assert_eq!(run.code, 0, "{}", run.stderr);
    let before = std::fs::read_to_string(sb.state.join("names").join("victim.status.json"))
        .expect("STATUS was written");
    let before: Value = serde_json::from_str(&before).unwrap();
    assert_eq!(before["outcome"], "done");

    let ls = kelir(&sb, &mock, &["sessions", "ls", "--json"], &[]).await;
    assert_eq!(ls.code, 0, "{}", ls.stderr);
    assert!(
        !ls.stderr.contains("status.json"),
        "STATUS files must not be parsed as names: {}",
        ls.stderr
    );
    let rows: Vec<Value> = serde_json::from_str(ls.stdout.trim()).unwrap();
    assert_eq!(rows.len(), 1, "no phantom name rows: {rows:?}");
    assert_eq!(rows[0]["name"], "victim");

    // A name that spells a STATUS file is refused; the record is untouched.
    let collision = kelir(
        &sb,
        &mock,
        &["run", "--name", "victim.status.json", "collision"],
        &[],
    )
    .await;
    assert_eq!(collision.code, 1, "{}", collision.stderr);
    assert!(collision.stderr.contains("reserved"));
    let after: Value = serde_json::from_str(
        &std::fs::read_to_string(sb.state.join("names").join("victim.status.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(after, before, "STATUS must not be clobbered by a name");
    clean(&sb).await;
}

/// `--json` on a scheduled run streams the event log as NDJSON and ends with
/// the result event, like `run --name X --json` without scheduling flags.
#[tokio::test]
async fn scheduled_run_honours_json() {
    let mock = Mock::start(vec![text("json answer")]).await;
    let sb = Sandbox::new("");
    let run = kelir(
        &sb,
        &mock,
        &[
            "run",
            "--name",
            "jsonsf",
            "--single-flight",
            "--json",
            "task",
        ],
        &[],
    )
    .await;
    assert_eq!(run.code, 0, "{}", run.stderr);
    let events: Vec<Value> = run
        .stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            serde_json::from_str(line).unwrap_or_else(|error| {
                panic!("stdout is not NDJSON ({error}): {}\n{}", line, run.stdout)
            })
        })
        .collect();
    assert!(
        events
            .iter()
            .any(|event| event["type"] == "session_started")
    );
    assert!(events.last().is_some_and(|event| event["type"] == "result"));
    assert!(
        !run.stdout.contains("json answer\n"),
        "no plain answer line"
    );
    assert_eq!(status(&sb, "jsonsf")["answer"], "json answer");
    clean(&sb).await;
}

fn fwd(path: impl AsRef<Path>) -> String {
    path.as_ref().to_string_lossy().replace('\\', "/")
}
