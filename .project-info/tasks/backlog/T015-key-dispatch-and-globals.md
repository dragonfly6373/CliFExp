# [T015] Key dispatcher and global bindings with chord fallbacks

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T015-key-dispatch-and-globals
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/crossterm/event/struct.KeyEvent.html
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md; .project-info/adr/0001-rust-ratatui-crossterm-stack.md, .project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T012
- **Status:** Backlog

## Objective
Implement a static keymap table (context → key → `Action`) covering ui-layout-and-state.md §6 global bindings, with the multi-key
sequences (`gg`, `gt`, `gT`) handled by a pending-prefix state with a 1 s timeout. Each `Action` is also reachable from the CLI (FR-1.4).

## Acceptance Criteria
- [ ] `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Alt+1..9`, `Ctrl+1` (when reported), `gt`/`gT` and `Alt+.`/`Alt+,` all map to the right actions (unit tests with synthetic KeyEvents)
- [ ] Key release/repeat events are filtered (only Press is handled on Windows)
- [ ] A test asserts every `Action` variant has a CLI command equivalent (the table is checked against the builtin/UI command registry once T040 exists; until then, against a list)
- [ ] `?` opens the help placeholder

## Implementation Steps
- [ ] Define the `Action` enum and the keymap tables per context
- [ ] Implement the pending-prefix sequence handling
- [ ] Filter `KeyEventKind::Press`
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
