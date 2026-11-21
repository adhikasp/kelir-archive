//! STEER-12 review: finding tests. The ignored ones prove a defect (run them with
//! `cargo test --test review_steer12 -- --ignored`); the others pin behaviour the
//! review relied on.

#![allow(
    clippy::assert_is_empty,
    clippy::assertions_on_constants,
    clippy::assigning_clones,
    clippy::bool_to_int_with_if,
    clippy::case_sensitive_file_extension_comparisons,
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::default_trait_access,
    clippy::derive_partial_eq_without_eq,
    clippy::doc_markdown,
    clippy::duration_suboptimal_units,
    clippy::equatable_if_let,
    clippy::explicit_iter_loop,
    clippy::format_push_string,
    clippy::future_not_send,
    clippy::if_not_else,
    clippy::ignored_unit_patterns,
    clippy::implicit_clone,
    clippy::implicit_hasher,
    clippy::items_after_statements,
    clippy::large_futures,
    clippy::lint_groups_priority,
    clippy::manual_assert,
    clippy::manual_is_variant_and,
    clippy::map_unwrap_or,
    clippy::match_same_arms,
    clippy::match_wildcard_for_single_variants,
    clippy::missing_const_for_fn,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::naive_bytecount,
    clippy::needless_collect,
    clippy::needless_continue,
    clippy::needless_pass_by_value,
    clippy::needless_pass_by_ref_mut,
    clippy::nonminimal_bool,
    clippy::option_if_let_else,
    clippy::option_option,
    clippy::or_fun_call,
    clippy::redundant_clone,
    clippy::redundant_closure_for_method_calls,
    clippy::ref_option,
    clippy::return_self_not_must_use,
    clippy::semicolon_if_nothing_returned,
    clippy::similar_names,
    clippy::single_char_pattern,
    clippy::single_match_else,
    clippy::single_option_map,
    clippy::stable_sort_primitive,
    clippy::struct_excessive_bools,
    clippy::struct_field_names,
    clippy::suboptimal_flops,
    clippy::suspicious_operation_groupings,
    clippy::too_long_first_doc_paragraph,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::trivially_copy_pass_by_ref,
    clippy::unchecked_time_subtraction,
    clippy::uninlined_format_args,
    clippy::unnecessary_lazy_evaluations,
    clippy::unnested_or_patterns,
    clippy::unreadable_literal,
    clippy::unused_async,
    clippy::unused_async_trait_impl,
    clippy::unused_peekable,
    clippy::unused_self,
    clippy::use_self,
    clippy::useless_let_if_seq,
    clippy::verbose_bit_mask,
    clippy::wildcard_imports
)]
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn python() -> Option<&'static str> {
    for name in ["python3", "python"] {
        let ok = Command::new(name)
            .args([
                "-c",
                "import sys; sys.exit(0 if sys.version_info >= (3, 9) else 1)",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
        if ok {
            return Some(name);
        }
    }
    None
}

/// One session log: one step per command, each a single bash call.
fn log_with(commands: &[&str]) -> String {
    let mut out = String::new();
    let mut seq = 1;
    let mut push = |line: serde_json::Value| {
        out.push_str(&line.to_string());
        out.push('\n');
    };
    push(
        serde_json::json!({"seq": seq, "ts": "2026-11-20T00:00:00.0Z", "type": "session_started",
        "id": "ses_x", "cwd": "C:/nowhere", "provider": "openrouter", "model": "m"}),
    );
    for (index, command) in commands.iter().enumerate() {
        let step = index + 1;
        let second = index * 2;
        let call = format!("call_{step}");
        seq += 1;
        push(
            serde_json::json!({"seq": seq, "ts": format!("2026-11-20T00:00:{second:02}.0Z"),
            "type": "step_started", "step": step}),
        );
        seq += 1;
        push(
            serde_json::json!({"seq": seq, "ts": format!("2026-11-20T00:00:{second:02}.5Z"),
            "type": "assistant", "step": step, "text": "",
            "tool_calls": [{"id": call, "name": "bash", "args": {"command": command}}],
            "finish_reason": "tool_calls"}),
        );
        seq += 1;
        push(
            serde_json::json!({"seq": seq, "ts": format!("2026-11-20T00:00:{second:02}.5Z"),
            "type": "usage", "step": step, "prompt_tokens": 100, "completion_tokens": 10,
            "cached_tokens": 0, "cache_write_tokens": 0, "cost": 0.0}),
        );
        seq += 1;
        push(
            serde_json::json!({"seq": seq, "ts": format!("2026-11-20T00:00:{second:02}.6Z"),
            "type": "tool_started", "call_id": call, "name": "bash", "input": {"command": command}}),
        );
        seq += 1;
        push(
            serde_json::json!({"seq": seq, "ts": format!("2026-11-20T00:00:{second:02}.9Z"),
            "type": "tool_settled", "call_id": call, "outcome": "ok", "exit_code": 0,
            "bytes": 1, "lines": 1, "spilled": false, "result": "x"}),
        );
    }
    out
}

fn read_calls(commands: &[&str]) -> Option<u64> {
    let python = python()?;
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("kelir-review-steer12-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("events.jsonl");
    std::fs::write(&path, log_with(commands)).unwrap();
    let output = Command::new(python)
        .arg(repo().join("scripts/metrics/trajectory.py"))
        .arg(&path)
        .args(["--commits", "0", "--json"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    json["total"]["read_calls"].as_u64()
}

/// Sanity: the commands the new prompt asks for ARE read calls.
#[test]
fn a_labelled_batch_is_one_read_call() {
    let Some(reads) = read_calls(&[
        "echo === a; sed -n 1,5p x; echo === b; git grep -n y src; echo === c; grep -A3 z f",
        "cd /c/x && cat a.rs",
    ]) else {
        return;
    };
    assert_eq!(reads, 2);
}

/// FINDING S2 (metrics): the classifier ignores redirects and in-place flags, so a
/// *write* through `cat`/`sed`/`echo` counts as a read call. The new prompt tells the
/// model to write notes, and a model that writes them with `cat > notes.md <<EOF`
/// (the old logs hold three such calls) inflates the very number the AFTER table is
/// compared on.
#[test]
fn a_write_is_not_a_read_call() {
    let Some(reads) = read_calls(&[
        "cat > notes.md <<'EOF'\nplan\nEOF",
        "sed -i 's/a/b/' src/x.rs",
        "echo plan >> notes.md",
        "find . -name '*.tmp' -delete",
        "git branch -D x",
        "git config user.name x",
        "sleep 5",
        "git show HEAD:f > out.txt",
    ]) else {
        return;
    };
    assert_eq!(reads, 0, "writes counted as reads");
}

/// FINDING N3 (metrics): `powershell -Command "Get-Content f"` is a read the brief
/// names ("powershell reads"); the double-quoted payload is one word and is not looked into.
#[test]
fn a_quoted_powershell_read_is_a_read_call() {
    let Some(reads) = read_calls(&[
        "powershell -NoProfile -Command \"Get-Content a.txt\"",
        "bash -c 'cat f'",
        "for f in src/*.rs; do wc -l $f; done",
        "grep \"a\\\"b\" f; cargo build",
    ]) else {
        return;
    };
    assert_eq!(reads, 3, "the quoted-escape call also builds");
}
