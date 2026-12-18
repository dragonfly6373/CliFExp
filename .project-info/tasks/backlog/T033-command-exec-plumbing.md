# [T033] Command execution plumbing: RunCommand effect, output routing, confirm prompts, cancel

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T033-command-exec-plumbing
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/architecture.md, .project-info/specs/ui-layout-and-state.md; .project-info/adr/0006-command-output-routing.md, .project-info/adr/0003-concurrency-std-threads-channels.md
- **Depends on:** T032, T011, T014, T017, T023
- **Status:** Backlog

## Objective
Connect the engine to the app. Enter in the CLI emits `Effect::RunCommand`, a worker runs the script, `CommandDone` applies the UI effects
(cd, reload explorer, open tab), and stdout is routed per adr/0006 (status line or the reusable Output tab; the Output tab is a T017 tab with a minimal
plain-text view until T051 lands). Add parse-error carets, the `ConfirmState` round-trip for builtins that ask (a channel back to the worker), the status-line spinner, and Ctrl+C cancel.

## Acceptance Criteria
- [ ] update() tests: 0, 1 and ≥ 2 lines route correctly. Errors are sticky until the next key
- [ ] Confirm round-trip test: the worker blocks on a confirm request, the user presses `y` or `n`, and the worker continues
- [ ] Ctrl+C during a long-running stub command sets the cancel token, and the outcome says `cancelled`
- [ ] Explorer reloads exactly once after a mutating command

## Implementation Steps
- [ ] Add the `Effect::RunCommand`/`AppEvent::CommandDone` handlers
- [ ] Implement the `Prompter` trait backed by a channel pair; add `Overlay::Confirm` rendering
- [ ] Use the T017 Output-tab API; render it as plain text until T051
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
