//! Windows live-drive regressions plus the cross-platform kill of a busy session.
#![allow(clippy::pedantic, clippy::nursery)]

use std::time::Duration;

use crate::support::*;
#[cfg(windows)]
use serde_json::{Value, json};

/// A gate script that holds the session's socket loop long enough that an
/// external `kelir kill` cannot get an answer from it.
fn slow_gate() -> &'static str {
    "[gates]\nprompt_submit = 'python3 -c \"import time; time.sleep(12)\"'\n"
}

#[tokio::test]
async fn kill_a_session_stuck_in_a_slow_gate_from_a_terminal() {
    let mock = Mock::start(vec![]).await;
    let mut live = LiveSession::start(&mock, &["run", "--json", "HELLO"], slow_gate()).await;
    // `prompt_submit` runs synchronously before the model call; by the time
    // `LiveSession::start` has read `session_started` the gate is under way.
    tokio::time::sleep(Duration::from_secs(1)).await;

    // A second process, with no KELIR_SOCK: this is the exact external-kill
    // path that used to fail with "the session did not answer in time".
    let second = Sandbox::from_live(&live);
    let output = second
        .kelir_with_ceiling(
            &mock.base_url(),
            &["kill", &live.id],
            &[],
            Duration::from_secs(25),
        )
        .await;
    assert_eq!(
        output.code, 0,
        "external kill failed: {} / {}",
        output.stdout, output.stderr
    );
    assert!(
        output.stdout.contains("owner pid") || output.stdout.contains("done"),
        "unexpected kill answer: {}",
        output.stdout
    );
    live.kill().await;
}

#[cfg(windows)]
#[tokio::test]
async fn bash_tool_writes_its_output_through_the_shim() {
    fn tool_turn(id: &str, name: &str, args: &Value) -> String {
        json!({
            "choices": [{"index": 0, "delta": {"tool_calls": [{"id": id, "type": "function",
                "function": {"name": name, "arguments": args.to_string()}}]}, "finish_reason": null}]
        })
        .to_string()
    }
    fn text_turn(text: &str) -> String {
        json!({
            "choices": [{"index": 0, "delta": {"content": text}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 1, "completion_tokens": 1}
        })
        .to_string()
    }
    fn sse(data: &str) -> String {
        format!("data: {data}\n\ndata: [DONE]\n\n")
    }

    let mock = Mock::start(vec![
        Reply::Sse(sse(&tool_turn(
            "c1",
            "bash",
            &json!({"command": "echo BASH-PATH-OK"}),
        ))),
        Reply::Sse(sse(&text_turn("done"))),
    ])
    .await;
    let sandbox = Sandbox::new("");
    let out = sandbox
        .kelir(&mock.base_url(), &["run", "--json", "PROBE"], &[])
        .await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let event = out
        .json_lines()
        .into_iter()
        .find(|event| event["type"] == "call_settled" && event["info"]["name"] == "bash")
        .expect("a settled bash call");
    assert_eq!(event["info"]["exit_code"], json!(0), "{event}");
    let text = event["info"]["result"].as_str().unwrap_or("");
    assert!(text.contains("BASH-PATH-OK"), "{event}");
}
