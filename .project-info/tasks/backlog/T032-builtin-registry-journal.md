# [T032] Builtin registry, clap argument parsing, ExecContext, FsOp journal

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T032-builtin-registry-journal
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/clap (try_parse_from, derive)
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/architecture.md; .project-info/adr/0005-in-process-command-engine.md
- **Depends on:** T031, T029
- **Status:** Backlog

## Objective
Create the builtin framework: a static registry (name, aliases, summary, arg spec for completion, `fn`), clap-derive argument structs
parsed with `try_parse_from`, `ExecContext` (cwd, cancel token, platform, config view, selection placeholder), `Output` collector, `CommandOutcome`,
`FsOp`/`Transaction` types, and the session journal with `:log`. Add one trivial builtin (`echo`) to prove the pipeline.

## Acceptance Criteria
- [ ] `echo a 'b c'` → stdout `a b c` via the full lex → parse → expand → dispatch pipeline (test)
- [ ] `<cmd> --help` returns clap usage as stdout. Unknown flags produce a coreutils-style error (test)
- [ ] Unknown command → `unknown command: foo (try :help)`
- [ ] The journal records Transactions with the command line and ops. `:log` formatting is tested
- [ ] The registry exposes the metadata needed by completion (T041) and help (T057)
- [ ] `ExecContext` carries `Arc<dyn VirtualFs>` (adr/0015), and `echo`-level tests run against `MemFs`

## Implementation Steps
- [ ] Define the types in `clifexp-engine::{exec, journal}`
- [ ] Implement the dispatcher and the v1.0 chaining/background gate errors
- [ ] Implement `echo`
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
