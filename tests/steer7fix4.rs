//! STEER-7 round 4 fixes: no verb logs request args wholesale. A canary secret in any argument of
//! any verb never appears in `events.jsonl`, the NDJSON stdout, `observe` output, or the answer.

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
mod support;

use serde_json::{Value, json};
use support::*;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

async fn raw(session: &LiveSession, request: Value) -> Value {
    let stream = kelir::ipc::connect(&session.session_dir, &session.id)
        .await
        .expect("connect");
    let (read, mut write) = tokio::io::split(stream);
    let mut lines = BufReader::new(read);
    let mut line = request.to_string();
    line.push('\n');
    let mut answer = String::new();
    write.write_all(line.as_bytes()).await.unwrap();
    write.flush().await.unwrap();
    lines.read_line(&mut answer).await.unwrap();
    serde_json::from_str(answer.trim()).unwrap_or(json!({"unparsed": answer}))
}

#[tokio::test]
async fn a_canary_in_any_argument_of_any_verb_is_never_logged_or_echoed() {
    let mock = Mock::start(vec![Reply::Sse(sse(&text_turn("ok", 0)))]).await;
    let mut session = LiveSession::start(&mock, &["run", "--keep", "--json", "go"], "").await;
    session.wait_for("turn_ended").await;
    let token = kelir::trust::read_token(&session.session_dir).unwrap();
    let canary = "CANARY-VERB-SECRET-7e-91c2d";
    let bg = kelir::util::path_string(&session.session_dir.join("bg"));
    let mut answers = Vec::new();
    for (verb, from) in [
        ("say", "ctl"),
        ("later", "ctl"),
        ("stop", "ctl"),
        ("model", "ctl"),
        ("tools", "ctl"),
        ("skills", "ctl"),
        ("view", "ctl"),
        ("compact", "ctl"),
        ("cancel", "ctl"),
        ("bg", "job"),
        ("bg-spawn", "job"),
        ("bg-claim", "job"),
        ("mcp", "mcp"),
        ("no-such-verb", "ctl"),
    ] {
        let args = json!({
            "text": "hello", "id": "bg_not_ours", "name": "bad name", "model": "a b",
            "path": "no/such/file.png", "disable": ["nope"], "dir": bg, "out": "",
            "cmd": "echo", "shell": [], "kind": "job", "cwd": "no-such-dir-7e",
            "token": canary, "key": canary, "capability": canary, "secret": canary,
            "env": [["SOME_API_KEY", canary]], "extra": canary
        });
        let answer = raw(
            &session,
            json!({"verb": verb, "from": from, "token": token, "args": args}),
        )
        .await;
        answers.push(answer.to_string());
    }
    let log = std::fs::read_to_string(session.session_dir.join("events.jsonl")).unwrap();
    let stderr = session.stderr();
    let (_, stdout) = session.end().await;
    assert!(!log.contains(canary), "the canary is in events.jsonl");
    assert!(
        !stdout.contains(canary),
        "the canary is in the NDJSON stdout"
    );
    assert!(!stderr.contains(canary), "the canary is in stderr");
    for answer in answers {
        assert!(!answer.contains(canary), "an answer echoes it: {answer}");
    }
}
