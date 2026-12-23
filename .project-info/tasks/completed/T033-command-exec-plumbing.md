# [T033] Command execution plumbing: RunCommand effect, output routing, confirm prompts, cancel

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/architecture.md, .project-info/specs/ui-layout-and-state.md; .project-info/adr/0006-command-output-routing.md, .project-info/adr/0003-concurrency-std-threads-channels.md
- **Depends on:** T032, T011, T014, T017, T023
- **Status:** Completed (user asked to run all of Phase 3, 2026-12-23)

## Objective
Connect the engine to the app. Enter in the CLI emits `Effect::RunCommand`, a worker runs the script, `CommandDone` applies the UI effects
(cd, reload explorer, open tab), and stdout is routed per adr/0006 (status line or the reusable Output tab; the Output tab is a T017 tab with a minimal
plain-text view until T051 lands). Add parse-error carets, the `ConfirmState` round-trip for builtins that ask (a channel back to the worker), the status-line spinner, and Ctrl+C cancel.

## Acceptance Criteria
- [x] update() tests: 0, 1 and ≥ 2 lines route correctly. Errors are sticky until the next key
- [x] Confirm round-trip test: the worker blocks on a confirm request, the user presses `y` or `n`, and the worker continues
- [x] Ctrl+C during a long-running stub command sets the cancel token, and the outcome says `cancelled`
- [x] Explorer reloads exactly once after a mutating command

## Implementation Steps
- [x] Add the `Effect::RunCommand`/`AppEvent::CommandDone` handlers
- [x] Implement the `Prompter` trait backed by a channel pair; add `Overlay::Confirm` rendering
- [x] Use the T017 Output-tab API; render it as plain text until T051
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Verified:** `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace` green (292 tests);
  `scripts/check-dep-direction.sh` ok. New core tests: `state::command_flow::tests` (13: job tracking, UI commands stay in-process,
  0/1/≥2 routing, help, sticky errors cleared by the next key, multi-error Output, caret, reload exactly once + journal, ChangeDir,
  Ctrl+C cancel vs clear, confirm round-trip for every answer, stale/superseded prompts, quit cancels) and `command::tests` (4 with a
  real `WorkerPool` and test builtins: outcome, worker blocks on two prompts until answered, dropped reply / cancel unblock a prompt,
  cancel stops a long-running command with `cancelled` and status 130). Desktop `view` test covers the caret split.
- **Changes:** engine `exec::prompt` (`Prompter`, `Choice`, `PromptRequest`, `NoPrompter`, `ScriptedPrompter`; `ExecContext.prompter`,
  `ask`, `confirm`). Core `command` module (`CommandRequest`, `ReplyTx`, `RunCommandHandler`, `ChannelPrompter`), `state::command_flow`,
  `CommandState`, `AppState.journal`, `CliErrorCaret`, `ConfirmAction::Command`, `Effect::CancelCommands`, `AppEvent::{CommandDone, ConfirmRequest}`;
  runtime registers the handler and keeps command cancel tokens. Desktop confirm dialog gets All/Cancel; desktop and TUI idle CLI show the
  caret line; TUI shows confirm prompts in the CLI line. Core now depends on clifexp-engine.
- **Deviation:** the plain-text Output tab already existed (T017), so no new view was needed. Commands may run concurrently; Ctrl+C cancels all of them.
- **Next:** T034 navigation builtins.
