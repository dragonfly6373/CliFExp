# [T032] Builtin registry, clap argument parsing, ExecContext, FsOp journal

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/clap (try_parse_from, derive)
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/architecture.md; .project-info/adr/0005-in-process-command-engine.md
- **Depends on:** T031, T029
- **Status:** Completed (user-approved 2026-12-23)

## Objective
Create the builtin framework: a static registry (name, aliases, summary, arg spec for completion, `fn`), clap-derive argument structs
parsed with `try_parse_from`, `ExecContext` (cwd, cancel token, platform, config view, selection placeholder), `Output` collector, `CommandOutcome`,
`FsOp`/`Transaction` types, and the session journal with `:log`. Add one trivial builtin (`echo`) to prove the pipeline.

## Acceptance Criteria
- [x] `echo a 'b c'` → stdout `a b c` via the full lex → parse → expand → dispatch pipeline (test)
- [x] `<cmd> --help` returns clap usage as stdout. Unknown flags produce a coreutils-style error (test)
- [x] Unknown command → `unknown command: foo (try :help)`
- [x] The journal records Transactions with the command line and ops. `:log` formatting is tested
- [x] The registry exposes the metadata needed by completion (T041) and help (T057)
- [x] `ExecContext` carries `Arc<dyn VirtualFs>` (adr/0015), and `echo`-level tests run against `MemFs`

## Implementation Steps
- [x] Define the types in `clifexp-engine::{exec, journal}`
- [x] Implement the dispatcher and the v1.0 chaining/background gate errors
- [x] Implement `echo`
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Verified:** `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace` all green.
  New `tests/exec.rs` (15 tests over `MemFs`: `echo a 'b c'` → `a b c`, vars/tilde/globs through `FsGlob`, leading `:`, empty lines,
  `--help` as stdout with `help` set, coreutils-style unknown-flag errors incl. `-h`, unknown command with span, chaining/background/pipe
  gate errors with spans, expansion errors, pre-cancelled context, registry metadata and `ArgSpec`, test builtins for journaled ops with
  normalized paths, partial failure, missing/extra operand). New `tests/journal.rs` (ids, `:log` formatting, offset, reversibility).
- **KB Consulted:** none (no Rust coverage). Upstream: clap 4.6 (`CommandFactory`, `FromArgMatches`, `ErrorKind`, `ContextKind::InvalidArg`, `ValueHint`).
- **Changes:** `src/builtins.rs` → `src/builtins/` (`mod` registry + `ArgSpec`, `args` clap glue + `BuiltinArgs`, `echo`); new `src/exec/`
  (`context`, `output`, `error`, `dispatch`); `src/journal.rs` implemented; `expand::normalize_operand` made public. Engine depends on `clap`.
- **Decisions:** recorded in specs/command-language.md §4 "Execution details (T032)". `:log` is formatted by `Journal::render_log`; wiring
  it as a UI command is T033/T040. `ExecContext.cancel` is a bare `Arc<AtomicBool>` (spec §4), so core's `CancelToken` can share it in T033.
- **Next:** user review to retire T032; then T033 (RunCommand effect, output routing, confirm prompts, cancel).
