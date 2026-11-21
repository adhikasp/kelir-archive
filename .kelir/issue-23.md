Part of #9. **Branch:** `rewrite/pt-toolchain` from `origin/rewrite` → PR into `rewrite`. **Depends on:** #10 (the test oracle judges this change). **Blocks:** #11 and everything after, so new code is written in the new style from the start.

**Before you start:** sync per #9 § *Sync before every step*: `origin/rewrite` must contain the latest `origin/main` (ask the integrator if not), and your job branch must be cut from or rebased onto the current `origin/rewrite`. Repeat before asking for review and before merge.

## Goal

**Latest toolchain, no compatibility floor** (maintainer, 2026-11-21: "bleeding edge if it brings benefit; I don't care about wider or backward compat"). `rust-version = "1.88"` goes. kelir builds on a **pinned nightly** and uses **every** language and std feature, stable or nightly, that deletes code, deletes `unsafe`/FFI, or shrinks the binary. "Newer" alone is not a reason.

This issue is also the **catalogue** for the whole plan. Every user-facing language feature the compiler knows has a verdict below, and each adoption names the phase that applies it. This PR does the toolchain and the mechanical adoptions; the later phases use the rest as they touch the code (their issues point back here).

### Sources (all at the exact toolchains used)

- **Stable:** rustc **1.100.0** (`0ef1bc386`, 2026-11-09). `RELEASES.md` from `rust-lang/rust` master, versions 1.70–1.100 (Language, Libraries, Stabilized APIs, Cargo).
- **Not yet in any release notes:** what is already stabilized for **1.101** (beta, release 2026-12-24) and **1.102** (nightly, release 2027-02-04). For std, every `#[stable(since = "1.101.0" | "CURRENT_RUSTC_VERSION")]` in `library/` at `c7d5ba59d` (§ 3b). For language, `accepted.rs` (only `optimize_attribute`, 1.101). For Cargo, the Cargo Book changelog sections 1.101 and 1.102. For codegen flags and lints, `rustc -C help` / `-W help` diffed between 1.100 and the nightly.
- **Nightly:** **nightly-2026-11-21** = rustc 1.102.0-nightly `c7d5ba59d8e1` (2026-11-20), which was the `rust-lang/rust` `main` HEAD on 2026-11-21. The catalogue was first built on nightly-2026-11-13 (`8eb778d04`). The diff to 11-21 was checked separately: `accepted.rs` has no change; `unstable.rs` adds `type_info` and the incomplete `extern_item_default_impls`; library adds `vec_repeat`, and `int_from_ascii` becomes stable. All probes were re-run on 11-21: 77 of 85 compile, and the 8 that do not are the expected ones (intentionally invalid, `must_not_suspend` firing as designed, Windows-only, or listed below as broken). The compiler's own feature registry at that commit: `compiler/rustc_feature/src/accepted.rs` (215 accepted language features, with versions), `unstable.rs` (264 unstable: 231 user-facing + 33 `internal`), and every `#[unstable(feature = …)]` in `library/{std,core,alloc}` (466 library features).
- **Verified, not read:** every **Adopt** and **Watch** row (language and library) was compiled, and run where it runs, on that nightly (x86_64 Linux) as a small test program; `must_not_suspend` was checked to *fire*. Windows-only APIs (`spawn_with_attributes`/`ProcThreadAttributeList`, `force_quotes`, `show_window`, `main_thread_handle`, `async_pipes`, `startupinfo`, `HomeDirs::known_folders`) were type-checked for `x86_64-pc-windows-msvc` (not executable here; the first CI run proves them). **Reject** rows were judged from their definition, and most were also compiled.

## 1. Toolchain, profiles, lints

**Measured** (2026-11-21, `origin/main` @ `704c242`, x86_64 Linux, `-j4`, clean target dir):

| | stable 1.100 LLVM | nightly Cranelift | nightly `-Zthreads=8` |
|---|---|---|---|
| dev build, clean | 37.9 s | 38.9 s | 43.8 s |
| dev build, incremental (touch `session.rs`, `tui.rs`) | 3.0 s | 2.7 s | 2.6 s |
| `cargo test --no-run`, clean / incremental | 52.6 s / 18.9 s | 48.4 s / 17.9 s | — |

Build-speed flags are **not worth it** (within noise). The incremental test build is dominated by linking ~60 test binaries, which #10 fixes. lld is already the default on x86_64 Linux (1.90).

| release binary (all run `kelir --version`) | bytes | vs now |
|---|---|---|
| now: fat LTO, cgu 1, strip | 9,460,712 | — |
| + `panic = "abort"`, `opt-level = "z"` (stable) | 5,461,608 | −42% |
| + nightly `-Zbuild-std=std,panic_abort -Zbuild-std-features=optimize_for_size` | 5,006,416 | −47% |

The release build also got faster: 2 min 25 s → 1 min 18 s.

- **`rust-toolchain.toml`**: `channel = "nightly-2026-11-21"`, `components = ["rustfmt", "clippy", "rust-src"]`. This is the single source of truth. `Cargo.toml` drops `rust-version`. CI installs from the file on all three OSes (`dtolnay/rust-toolchain@stable` goes). **Bumping the pin** is part of § Sync at each phase start (integrator): take the newest nightly with `clippy` + `rustfmt`, rerun the gate, re-run the § 4 **Watch** probes, and commit the bump alone. A nightly that ICEs is skipped, never worked around.
- **Release**: `panic = "abort"`, `opt-level = "z"`, fat LTO, `codegen-units = 1`, `strip`; build-std + `optimize_for_size` via `.cargo/config.toml` for release only. Hot paths get `#[optimize(speed)]` (see § 2: SSE parser, fold, markdown wrap); measure streaming render latency in the live drive. Report size and idle TUI RSS on all 3 OSes. If an OS cannot build with build-std, it ships the stable-flags binary and the PR says why.
- **`panic = "abort"` is a behaviour change**: a panic in a tokio task ends the process instead of becoming a `JoinError`. That is acceptable because sessions are crash-durable (resume), and `rg 'is_panic|JoinError|into_panic' src` is empty at `704c242`. The TUI panic hook still runs and must restore the terminal (PTY test). Tests keep `panic = "unwind"`.
- **Edition**: `2024` is the newest. `edition = "future"` exists on nightly but has no defined content and is rejected.
- **Lints as the adoption engine**: `[lints.rust]` `unsafe_op_in_unsafe_fn`, `unused_qualifications`, `unreachable_pub`, `missing_debug_implementations` = `warn`; `[lints.clippy]` `pedantic` + `nursery` = `warn` with an explicit, commented allow-list; Cargo `build.warnings = "deny"` (1.97) in CI so warnings fail without re-flagging the build; `[lints.cargo]` (1.100); the new nightly lints `let_underscore_drop_guard` (catches `let _ = guard;` dropping a `DropGuard` at once) and `unevaluated_default_field_value` = `deny`. Nightly clippy carries the newest `manual_*` lints (`manual_let_else`, `manual_is_variant_and`, `manual_inspect`, `manual_ok_err`, …), which push code onto the newest std mechanically. Every `#[allow]` becomes `#[expect(lint, reason = "…")]` (1.81).

## 2. Stable language features (accepted.rs, 1.70 → 1.101)

| feature (version) | verdict | where |
|---|---|---|
| `async_fn_in_trait` + `return_position_impl_trait_in_trait` (1.75) | **Adopt**: the `Feature` trait's hooks are plain `async fn`, with static dispatch (§ 4: dyn is not ready) | #18 |
| `async_closure` (1.85) | **Adopt**: `impl AsyncFn(..)` for callbacks into the runner and the feature hooks instead of `Fn() -> impl Future` / boxed futures (1 `Pin<Box<dyn Future>>` today) | #17, #18 |
| `let_chains` (1.88) | **Adopt everywhere** (38 uses today); nested `if let` / `match`-in-`if` become chains | #11 onward |
| `if_let_guard` (1.95) | **Adopt** in verb/event dispatch matches | #18, #22 |
| `never_type` (1.100) | **Adopt**: `-> !` for exit/deadline paths; `Result<T, !>` where nothing can fail | #23 |
| `cfg_select!` (1.95) | **Adopt**: the 14 functions defined 2–3× under `#[cfg(unix)]/#[cfg(windows)]/#[cfg(not(..))]` (`detach` ×3, `kill_tree` ×3, `close_handle_inheritance` ×2, …) become one each | #23, #17 |
| `optimize_attribute` (accepted 1.101, on our nightly) | **Adopt** with `opt-level = "z"`: `#[optimize(speed)]` on the SSE parser, `fold`, markdown wrapping, spill scan | #23 |
| `lint_reasons` (`#[expect]`, 1.81) | **Adopt**: every `#[allow]` → `#[expect(.., reason)]` | #11 |
| `exclusive_range_pattern` (1.80) | **Adopt** for status-code and byte-range matches (`400..500 =>`) | #11, #17 |
| `inline_const` (1.79) | **Adopt** for compile-time asserts on limits (`const { assert!(SPILL_HEAD < SPILL_MAX) }`) | #11 |
| `associated_type_bounds` (1.79) | Adopt where it shortens bounds (`impl Iterator<Item: AsRef<str>>`) | as touched |
| `precise_capturing` / `_in_traits` (`use<..>`, 1.82/1.87) | Adopt only where an `impl Trait` return over-captures a lifetime | as touched |
| `raw_ref_op` (`&raw`, 1.82) | **Adopt** for Win32 out-params (7 `as *mut`/`as *const` casts today) | #17, #23 |
| `unsafe_attributes`, `unsafe_extern_blocks` (1.82) | Already required by edition 2024; keep | — |
| `min_exhaustive_patterns` (1.82) | Adopt: `let Ok(x) = r` on `Result<T, !>`/`Infallible` | as touched |
| `diagnostic_namespace` (1.78), `do_not_recommend` (1.85) | Adopt `#[diagnostic::on_unimplemented]` on `Feature` so a missing hook impl names the boundary | #18 |
| `trait_upcasting` (1.86) | N/A unless a `dyn` hierarchy survives #18 | — |
| `generic_arg_infer` (1.89), `impl_trait_projections` (1.74) | Use when it applies | as touched |
| `cfg_boolean_literals` (1.88), `c_str_literals` (1.77) | Low value (no C strings on Unix today; Win32 uses wide strings) | — |
| `if_let_rescope`, `shorter_tail_lifetimes`, `expr_fragment_specifier_2024` (1.83–1.84) | Edition 2024 behaviour, already on | — |
| `naked_functions` (1.88), `asm_goto` (1.87), `asm_const` (1.82), `asm_cfg` (1.93), `c_unwind` (1.81), `c_variadic*` (1.99), `extern_system_varargs` (1.93), `extended_varargs_abi_support` (1.91), `abi_custom` (1.100), `abi_thiscall` (1.73), `repr128` (1.89), `raw_dylib` (1.71), `packed_bundled_libs` (1.74), `result_ffi_guarantees` (1.84), `const_*` (1.82–1.83: `const_mut_refs`, `const_refs_to_cell`, `const_refs_to_static`, `const_extern_fn`, `const_fn_floating_point_arithmetic`), `offset_of_nested` (1.82), `debugger_visualizer` (1.71), `collapse_debuginfo` (1.79), `imported_main` (1.79), `type_privacy_lints` (1.79), `custom_code_classes_in_docs` (1.80), `cfg_target_abi` (1.78), `target_feature_11` (1.86), all `*_target_feature` / `keylocker_x86` / `sha512_sm_x86` / `cfg_target_has_atomic_equal_alignment` (1.89–1.97) | **N/A**: FFI/ABI/asm/const-eval/target features kelir has no use for | — |

## 3. Stable std APIs (RELEASES.md 1.70 → 1.100) that replace kelir code

| API (since) | replaces | where |
|---|---|---|
| `File::try_lock`/`lock`/`unlock` (1.89) | `governor.rs` `libc::flock` + Windows `LockFileEx`; `ipc.rs` `session.lock` `flock`; check `joblock.rs` | #23 |
| `Child::main_thread_handle` (1.100, Win) | `proc.rs` resuming a `CREATE_SUSPENDED` child by walking a ToolHelp snapshot of all threads. Prefer § 5's `spawn_with_attributes` (no suspend at all); keep this only if that cannot work | #17 |
| `CommandExt::show_window` (1.100, Win) | `STARTUPINFO` plumbing that only hides a window | #17 |
| `core::mem::DropGuard` (1.100) | the "run on scope exit" `impl Drop` structs (11 today): terminal restore, lock release, kill-on-drop | #23, as touched |
| `str::floor_char_boundary`/`ceil_char_boundary` (1.91) | the 7 manual `is_char_boundary` loops in truncation | #11 |
| `str::trim_prefix`/`trim_suffix` (1.100), `strip_circumfix` (1.98), `split_at_checked` (1.80), `trim_ascii` (1.80) | path unquoting (`attachments.rs`), fence/marker stripping, header parsing | as touched |
| `fmt::from_fn` (1.93) | one-off `Display` wrapper types | as touched |
| `std::env::home_dir` (un-deprecated 1.87, Unix fallback 1.90) | `paths::home` reading `HOME`/`USERPROFILE` by hand (keep `KELIR_HOME` for tests) | #23, or superseded by § 5 `HomeDirs` |
| `LazyLock` (1.80), `LazyLock::get` (1.94) | `OnceLock` + `get_or_init` statics (3) — where a global must remain at all (#18 removes most of the 12 global statics) | #18 |
| `Option::is_none_or` (1.82), `is_some_and` (1.70), `take_if` (1.80), `map_or_default` (1.98), `Result::inspect_err` (1.76), `Result::flatten` (1.89), `bool::ok_or` (1.98) | the corresponding manual matches (clippy flags them) | #11 |
| `Vec::extract_if` (1.87), `HashMap::extract_if` (1.88), `BTreeMap::extract_if` (1.91), `Vec::pop_if` (1.86), `Vec::push_mut` (1.95), `Vec::from_fn` (1.100) | registry pruning (children, bg, MCP pending), queue draining | #18 |
| `std::io::pipe` (1.87) | any hand-made pipe (after #12 removes the child link pipe, check the shim) | #17 |
| `File::create_new` (1.77), `fs::exists` (1.81), `fs::set_times` (1.99) | `atomic.rs` open-options dance; tests shelling out to `touch` (the long-standing macOS BSD-`touch` failure: fix it here) | #23 |
| `Duration::from_mins`/`from_hours` (1.91) | duration parsing arithmetic | #16 |
| `assert_matches!` (1.96) | 12 `assert!(matches!(..))` in tests | #10 |
| `io::Error::other` (1.74), `IsTerminal` (1.70; already used) | `io::Error::new(ErrorKind::Other, ..)` | #11 |
| `Iterator::is_sorted` (1.82), `iter::repeat_n` (1.82), `slice::chunk_by` (1.77), `array_windows` (1.94), `Peekable::next_if_map` (1.94) | manual loops where they appear | as touched |
| Cargo: `build.warnings` (1.97), `[lints.cargo]` (1.100), `build.build-dir` (1.91, one shared intermediate dir for all job worktrees), dependency cooldowns `min-publish-age` (1.100) | flag plumbing; per-worktree rebuilds; supply-chain hygiene for Dependabot bumps | #23 |

## 3b. Stabilized after 1.100 (in our nightly; stable in 1.101 on 2026-12-24 or in 1.102)

| API / config (since) | replaces | where |
|---|---|---|
| `CommandExt::inherit_handles(false)` (1.101, Windows) | candidate replacement for `main.rs` `close_handle_inheritance` (clearing `HANDLE_FLAG_INHERIT` on our own std handles so a bg job does not hold `kelir run --json \| jq` open). Combine with `spawn_with_attributes` + a `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` when the child still needs explicit stdio handles (type-checked) | #17 |
| `ExitCodeExt::from_raw(u32)` (1.101, Windows) | passing a child's exact exit code through on Windows (gates, `run` exit codes) | #17 |
| `<[T]>::split_once`/`rsplit_once` (1.101) | byte-level splitting in the SSE parser and `/proc/<pid>/stat` start-time parsing without UTF-8 detours (verified) | #17, as touched |
| `{integer}::from_ascii_bytes`/`from_ascii_bytes_radix` (1.102) | parsing numbers straight from bytes (`Retry-After`, `/proc`, status codes) (verified) | as touched |
| `Result::into_ok`/`into_err` (1.101) | `match r { Ok(v) => v, Err(e) => match e {} }` on `Result<T, !>` (verified) | as touched |
| `sync::SyncView` (1.101; the `exclusive_wrapper` feature, renamed from `Exclusive`) | making a `Send`-only value usable in `Sync` shared state without a `Mutex` (verified) | #18 |
| `Arc::is_unique` (1.101), `Vec::try_remove` (1.101), `String::into_chars` (1.101), `fmt::Debug{Struct,…}::field_with`/`entry_with` (1.101) | small conveniences | as touched |
| Cargo `profile.trim-paths` (1.101) | **strips local build paths from the release binary**: the public-repo rule says no private paths ship. Set `trim-paths = "all"` in `[profile.release]` | #23 |
| Cargo `build.profile` / `install.profile` (1.101) | a `cargo install` that uses the size-optimized profile without extra flags | #23 |
| `rustc -C embed-metadata` (stable flag in the nightly) | try `-C embed-metadata=no` on dev/test builds; it shrinks rlibs and links, so measure test-build time | #23 |

## 4. Unstable language features (all 233 user-facing on nightly-2026-11-21)

**Adopt** (allow-list; enable in `src/lib.rs`):

| feature | use | where |
|---|---|---|
| `type_info` (new in nightly-2026-11-21) | **compile-time reflection**: `const NAMES: [&str; N]` of an enum's variant names, and `variant(i).docs()` gives each variant's doc comment. This generates `Verb::NAMES`, the event-type name table and the docs drift test from the enums themselves, so nothing is hand-listed. Verified: `["Say", "Stop", "Model"]` plus their `///` lines. The calls are `comptime`, so they must sit directly in a `const` initializer, not inside a `const fn` | #15, #22 |
| `default_field_values` | `struct Compaction { at: f32 = 0.8, .. }` + `#[derive(Default)]` + `Compaction { at: 0.9, .. }`: deletes the hand-written `impl Default`s (7) and default constants in `config.rs`. Defaults must be const expressions (`Option<String> = None` works; `"x".into()` does not) | #22 (config), #23 (existing structs) |
| `try_blocks` (+ `try_blocks_heterogeneous` for `try bikeshed Option<T> {}`) | multi-step fallible sections that today become a helper fn or closure only to use `?` | as touched |
| `gen_blocks` (and `iter_macro` lib) | hand-written iterator structs: log tailing, line splitting, fold walks, event filtering | #18, #19 |
| `return_type_notation` | `Send` bounds on `Feature`'s `async fn` hooks where futures are spawned: `F: Feature<on_incoming(..): Send>` | #18 |
| `impl_trait_in_assoc_type`, `type_alias_impl_trait` | name the stream/future types in provider and runner APIs instead of boxing | #17, #18 |
| `async_trait_bounds` (`impl async Fn`) | callback bounds in the runner/feature API, with `async_closure` | #17, #18 |
| `deref_patterns` | `match s { "say" => .. }` on `String`, and `deref!(Some(v))` through `Box`: verb parsing, config and event matches without `.as_str()` / `as_deref()` hops | #18, #22 |
| `postfix_match` | `.match {}` at the end of combinator chains (provider response handling) | as touched |
| `super_let` | temporaries that must outlive a block (`let x = { super let v = ..; &v }`) | as touched |
| `exhaustive_patterns`, `never_patterns`* | with `!`: no dead `Err(_) => unreachable!()` arms (*`never_patterns` is incomplete: use only `exhaustive_patterns` until it is not) | as touched |
| `trait_alias` | `trait Sink = FnMut(&str) + Send + 'static;` for UI/log sink bounds repeated across modules | #18, #19 |
| `derive_from` (`#[derive(std::from::From)]`) | newtype ids (`CallId`, `SessionId`, `JobId`): delete manual `From` impls | #22 |
| `macro_metavar_expr`, `macro_metavar_expr_concat`, `macro_derive`, `macro_attr`, `decl_macro` | one `macro_rules!` derive/attr generating the per-feature boundary dispatch in `Features` and the event-name table, instead of repeated hand-written match arms | #18, #22 |
| `impl_restriction` (`pub impl(crate) trait Feature`), `mut_restriction` (`pub mut(crate) field`) | enforce "only the core implements boundaries / writes the log", in the type system instead of in prose | #18 |
| `final_associated_functions` | `final fn` on `Feature` helpers that features must not override (e.g. the logging wrapper) | #18 |
| `must_not_suspend` | `#[must_not_suspend]` on the log-writer guard and any `std` lock guard: holding one across `.await` becomes a compile error (verified: it fires) | #18 |
| `new_range` | `Copy` ranges for spill windows and byte spans (no `.clone()` of ranges) | as touched |
| `type_changing_struct_update`, `import_trait_associated_functions`, `stmt_expr_attributes`, `closure_lifetime_binder`, `associated_type_defaults`, `named_fn_trait_parameters`, `impl_trait_in_bindings` | small conveniences; use where one deletes a line | as touched |

**Watch** (works on our nightly but `incomplete_features`: the compiler warns it may be unsound or ICE. Re-probe at every pin bump and adopt when it is no longer incomplete):
`ergonomic_clones` (`use ||` closures and `x.use`: would delete the ~21 `let x = y.clone();` lines before `move` closures / 37 `tokio::spawn`s) · `move_expr` (same goal) · `async_drop` (async kill-on-drop for process trees) · `async_fn_in_dyn_trait` (**fails today**: `E0038`, so #18 uses static dispatch) · `pin_ergonomics` (`&pin mut self`) · `never_patterns` · `guard_patterns` (**fails today**: `E0381` even on `Some(x if x > 2) => x`) · `loop_match` (SSE/markdown state machines as a fused `loop`+`match`; works on a minimal state machine) · `explicit_tail_calls` · `contracts` (`#[requires]`/`#[ensures]` on fold/spill invariants) · `unsafe_fields` (Win32 handles) · `fn_delegation` (`reuse Inner::method`) · `specialization` · `generic_const_exprs` and the `gca_*` family · `inherent_associated_types` · `mut_ref` · `unsafe_binders`.

**Reject** (works, but a cost with no gain here): `async_for_loop` (needs `AsyncIterator`; tokio streams are what we consume) · `yeet_expr` (`return Err(..)` is clearer) · `min_specialization` (fragile, no use) · `negative_impls` · `auto_traits` · `marker_trait_attr` · `with_negative_coherence` · `arbitrary_self_types*` · `adt_const_params`/`min_adt_const_params` (an `Os` const param is clever, `cfg_select!` is simpler) · `generic_assert` (`assert_matches!` + plain messages suffice) · `global_registration` (an explicit `Features` list is clearer) · `frontmatter` (cargo scripts only) · `custom_test_frameworks` (nextest) · `cfg_version` (the toolchain is pinned) · `coroutines`/`coroutine_clone`/`yield_expr` (use `gen_blocks`) · `dropck_eyepatch`, `fundamental`, `unboxed_closures`, `rustc_private`, `no_core`, `structural_match`, `trivial_bounds`, `transmute_generic_consts`, `transparent_unions`, `extern_types`, `export_stable`, `extern_item_impls`, `checked_type_aliases`, `marked_unchecked_type_aliases`, `forced_keywords`, `forget_trait`, `move_trait`, `field_projections`, `reborrow`, `sized_hierarchy`, `splat`, `fn_static`, `function_arg_const_generics`, `generic_const_items`, `generic_const_parameter_types`, `generic_pattern_types`, `unsized_const_params`, `unnamed_enum_variants`, `non_lifetime_binders`, `anonymous_lifetime_in_impl_trait`, `impl_trait_in_fn_trait_return`, `more_qualified_paths`, `half_open_range_patterns_in_slices`, `offset_of_enum`, `offset_of_slice`, `ref_pat_eat_one_layer_2024*`, `supertrait_item_shadowing`, `multiple_supertrait_upcastable`, `unqualified_local_imports`, `where_clause_attrs`, `custom_inner_attributes`, `proc_macro_hygiene`, `register_tool`, `fmt_debug`, `deprecated_suggestion`, `large_assignments`, `instrument_fn`, `loop_hints`, `macro_guard_matcher`, `const_*` (`const_async_blocks`, `const_block_items`, `const_closures`, `const_destruct`, `const_for`, `const_precise_live_drops`, `const_trait_impl`, `const_try`, `const_c_variadic`), `diagnostic_on_*`/`diagnostic_opaque`, `doc_cfg`/`doc_masked`/`doc_notable_trait`/`intra_doc_pointers`/`rustdoc_missing_doc_code_examples`, `async_fn_track_caller`/`closure_track_caller`, `strict_provenance_lints`, `non_exhaustive_omitted_patterns_lint`, `explicit_extern_abis`, `alloc_error_handler`, `thread_local` (std's `thread_local!` suffices), `static_align`, `fn_align`, `patchable_function_entry`, `sanitize`, `coverage_attribute`, `cfi_encoding`, `effective_target_features`, `f16`/`f16b`/`f128`.

**N/A** (platform, ABI or target features; plus `extern_item_default_impls`, new and incomplete, used for `extern` item defaults): every `*_target_feature` (aarch64, apx, arm, avr, avx10, bpf, clflushopt, csky, ermsb, fma4, hexagon, lahfsahf, loongarch, m68k, mips, movdir64b, movdiri, movrs, nvptx, powerpc, prfchw, riscv, rtm, s390x, sparc, wasm, x87, xop, xtensa, x86_amx_intrinsics), every `abi_*` and `rust_*_cc`, `asm_*`, `c_variadic_experimental_arch`, `naked_functions_*`, `cmse_nonsecure_entry`, `ffi_const`/`ffi_pure`, `simd_ffi`, `linkage`, `link_arg_attribute`, `native_link_modifiers_as_needed`, `raw_dylib_elf`, `used_with_arg`, `cfg_overflow_checks`, `cfg_relocation_model`, `cfg_sanitize`, `cfg_sanitizer_cfi`, `cfg_target_compact`, `cfg_target_has_atomic`, `cfg_target_object_format`, `cfg_target_thread_local`, `cfg_ub_checks`, `cfg_contract_checks`, `associated_const_underscore`, `test_incomplete_feature`. The 33 `internal` features are compiler/std-only by definition.

## 5. Unstable std library features (of 466; the rest are internals, platforms or numerics)

**Adopt** (allow-list):

| feature | API | replaces | where |
|---|---|---|---|
| `windows_process_extensions_raw_attribute` | `CommandExt::spawn_with_attributes` + `ProcThreadAttributeList` with `PROC_THREAD_ATTRIBUTE_JOB_LIST` | spawning **directly into the Job Object**: no `CREATE_SUSPENDED`, no resume, no ToolHelp thread walk, no race (type-checked for windows-msvc) | #17 |
| `windows_process_extensions_force_quotes` | `CommandExt::force_quotes` | part of `shellcmd`'s hand-rolled Windows argv quoting; check what remains | #17 |
| `process_setsid` | `CommandExt::setsid(true)` | `pre_exec(|| libc::setsid())` for bg jobs (verified: runs) | #17 |
| `unix_send_signal`, `unix_kill_process_group` | `ChildExt::send_signal`, `send_process_group_signal`, `kill_process_group` | `libc::kill`/`killpg` calls in `proc.rs`/`bg.rs`/`signals.rs` (verified: SIGTERM to the group) | #17 |
| `exit_status_error` | `ExitStatus::exit_ok()` | manual `status.success()` / code juggling in the runner, gates, notify | #17 |
| `fs_home_dirs` | `std::fs::HomeDirs` via `HomeDirsExt::xdg()` (Unix), `::sysdir()` (macOS), `::known_folders()` (Windows): `state_home()`, `config_home()`, `cache_home()` | most of `paths.rs` (per-OS XDG / Library / AppData logic); one `cfg_select!` picks the constructor (verified on Linux; type-checked on Windows) | #22 |
| `random` | `std::random::{Rng, SystemRng}` → `SystemRng.fill_bytes(&mut [u8; 32])`, `random::<u64>(..)` | the session token's `BCryptGenRandom` FFI and Unix randomness code; possibly the `ulid` crate's randomness | #12, #22 |
| `rename_noreplace` | `fs::rename_noreplace(tmp, path)` | `atomic::publish_new`: write a temp file, then rename-if-absent, so the published file always has its full content (verified: second rename → `AlreadyExists`) | #16 (lock), #22 |
| `nonpoison_mutex` | `std::sync::nonpoison::Mutex` | `.lock().unwrap()` on std mutexes (poisoning is moot under `panic = "abort"`) | as touched |
| `once_cell_try` | `OnceLock::get_or_try_init` | fallible lazy init (models cache, credentials) | as touched |
| `duration_constructors` | `Duration::from_days`/`from_weeks` | the `d`/`w` units in duration parsing | #16 |
| `normalize_lexically` | `Path::normalize_lexically` | hand path cleanup for attachments and sources | as touched |
| `error_reporter` | `std::error::Report::new(e).pretty(true)` | hand-joined error chains in CLI output | #22 |
| `iter_intersperse`, `str_split_remainder`, `str_lines_remainder`, `vec_peek_mut`, `hash_map_macro`, `file_buffered` | small conveniences | as touched |

**Watch:** `async_iterator`/`async_iter_from_iter` (only if tokio streams go), `oneshot_channel` (tokio's is used), `linux_pidfd` (exact process identity on Linux, but not portable and not storable in a lock file), `windows_process_extensions_async_pipes`, `windows_process_extensions_startupinfo`, `deadline_api`, `command_resolved_envs`.

Anything not in the **Adopt** tables needs a new row here (what it deletes, how it was verified) before it is used. #20's shape stage enforces that every `#![feature(..)]` in `src/lib.rs` is on these lists and that there is no `#![feature]` anywhere else.

## Acceptance (this PR)

- [ ] `rust-toolchain.toml` pinned; CI on 3 OSes uses it; no `rust-version`.
- [ ] Release size and idle TUI RSS before/after on Linux, macOS, Windows (expected ~5.0 MB on Linux, from 9.46 MB); `#[optimize(speed)]` hot paths with a before/after streaming render timing.
- [ ] TUI restores the terminal after a forced panic under `panic = "abort"` (PTY test).
- [ ] Lints of § 1 on; `#[allow]` → `#[expect]`; clippy pedantic/nursery green with a reasoned allow-list.
- [ ] Rows marked `#23` in §§ 2–3 adopted; `rg 'libc::flock|LockFileEx' src` is empty.
- [ ] `src/lib.rs` `#![feature(..)]` lists exactly the adopted features in use so far (later phases add from the lists).
- [ ] Whole suite and request snapshots green; `scripts/loc.sh` before/after.

