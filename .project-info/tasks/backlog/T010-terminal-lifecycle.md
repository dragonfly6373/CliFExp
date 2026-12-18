# [T010] Terminal lifecycle guard, panic hook and signal handling

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T010-terminal-lifecycle
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/ratatui (init/restore), docs.rs/crossterm, docs.rs/signal-hook, docs.rs/ctrlc
- **Local Specs & ADRs:** .project-info/specs/architecture.md, .project-info/specs/quality-and-nfr.md; .project-info/adr/0001-rust-ratatui-crossterm-stack.md
- **Depends on:** T002
- **Status:** Backlog

## Objective
Implement `TerminalGuard` per architecture.md §4: raw mode, alt screen, bracketed paste, hidden cursor and keyboard enhancement
flags (when supported). Add a chained panic hook and Drop-based restore, and route SIGTERM/SIGHUP/console-close to a graceful quit flag (NFR-3).

## Acceptance Criteria
- [ ] After a normal quit, the panic path (`CLIFEXP_TEST_PANIC=1`) and SIGTERM, the shell prompt works normally: echo on, cursor visible, main screen
- [ ] The panic message is printed after restore, so it is readable
- [ ] Keyboard enhancement flags are pushed only if `supports_keyboard_enhancement()` is true, and are popped on restore
- [ ] Unit-testable pieces (the restore sequence builder) have tests. A manual check on Linux is recorded in notes, with macOS/Windows deferred to T062

## Implementation Steps
- [ ] Implement the guard in `clifexp/src/terminal.rs`
- [ ] (from T002) Remove the `use crossterm as _;` / `use ratatui as _;` placeholders in `clifexp/src/main.rs` once these crates are used
- [ ] Install the panic hook before entering; chain the previous hook
- [ ] Add the signal handling thread that sends `AppEvent::Quit`-equivalent
- [ ] Add the `CLIFEXP_TEST_PANIC` hook (debug and test builds plus the env var)
- [ ] Manual verification and notes

## Session Notes & Progress Ledger
_No sessions yet._
