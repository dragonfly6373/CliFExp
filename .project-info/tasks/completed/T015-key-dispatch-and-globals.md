# [T015] Key dispatcher and global bindings with chord fallbacks

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase1-foundation
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/crossterm/event/struct.KeyEvent.html
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md; .project-info/adr/0001-rust-ratatui-crossterm-stack.md, .project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T012
- **Status:** Completed

## Objective
Implement a static keymap table (context → key → `Action`) covering ui-layout-and-state.md §6 global bindings, with the multi-key
sequences (`gg`, `gt`, `gT`) handled by a pending-prefix state with a 1 s timeout. Each `Action` is also reachable from the CLI (FR-1.4).

## Acceptance Criteria
- [x] `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Alt+1..9`, `Ctrl+1` (when reported), `gt`/`gT` and `Alt+.`/`Alt+,` all map to the right actions (unit tests with synthetic KeyEvents)
- [x] Key release/repeat events are filtered (only Press is handled on Windows)
- [x] A test asserts every `Action` variant has a CLI command equivalent (the table is checked against the builtin/UI command registry once T040 exists; until then, against a list)
- [x] `?` opens the help placeholder

## Implementation Steps
- [x] Define the `Action` enum and the keymap tables per context
- [x] Implement the pending-prefix sequence handling
- [x] Filter `KeyEventKind::Press`
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-21 (Session 1)
- **Verified:** `cargo clippy --workspace --all-targets -- -D warnings` passed (0 warnings/errors). User verified `cargo test --workspace` passed.
- **KB Consulted:** `.project-info/specs/ui-layout-and-state.md`, `.project-info/adr/0001-rust-ratatui-crossterm-stack.md`, `.project-info/adr/0004-state-machine-update-effects.md`.
- **Changes:**
  - `crates/clifexp/src/state/keymap.rs`, `mod.rs`: defined `Action` (with `ALL` and `cli_command()`), `KeyContext`, `PendingKey` (`PENDING_KEY_TIMEOUT = 1s`), static single-key and chord tables (`GLOBAL`, `EXPLORER`, `IMAGE_MODAL`, `DOCUMENT_TAB`), `lookup_key`, `lookup_chord`, `is_chord_prefix`.
  - `crates/clifexp/src/state/types.rs`: added `pending_key: Option<PendingKey>` to `AppState` and `TabSet::{next, prev, open_help}`.
  - `crates/clifexp/src/state/update.rs`: replaced ad-hoc viewport/modal key handlers with keymap dispatcher + pending-prefix timeout handling + Help placeholder tab (`?`), and added unit tests covering all chords/fallbacks, `Release`/`Repeat` filtering, 1 s timeout, `?` Help tab, and CLI command registry coverage.
- **Next:** Retired to `.project-info/tasks/completed/`; activate T016.
