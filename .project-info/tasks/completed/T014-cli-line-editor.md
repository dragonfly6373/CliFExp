# [T014] CLI line editor: modes, editing keys, session history

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase1-foundation
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/unicode-segmentation, docs.rs/unicode-width
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/ui-layout-and-state.md; .project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T012, T013
- **Status:** Completed

## Objective
Implement `CliState` editing per command-language.md §1: cursor movement by grapheme, the word/line kill keys, prefix-filtered
↑/↓ history (session only), paste handling (bracketed paste is inserted as-is, with newlines turned into spaces), and horizontal scrolling of long input.

## Acceptance Criteria
- [x] Unit tests for every editing key, including multi-byte/wide characters (CJK, emoji) and cursor position by display width
- [x] History: no consecutive duplicates; ↑ with the prefix `cp` only recalls lines starting with `cp`; editing a recalled line doesn't mutate history
- [x] Enter in Command mode emits `Effect::RunCommand` (stub executor) with the raw line; in Filter mode Enter keeps the filter and returns focus
- [x] Snapshot: a long input scrolls and keeps the cursor visible

## Implementation Steps
- [x] Implement the grapheme-aware buffer (`String` + cursor byte index)
- [x] Implement key handling in update() for `Focus::Cli`
- [x] Render the cursor via `frame.set_cursor_position`
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-21 (Session 1)
- **Verified:** `cargo clippy --workspace --all-targets -- -D warnings` passed (0 warnings/errors). User verified `cargo test --workspace` passed.
- **KB Consulted:** `.project-info/specs/command-language.md`, `.project-info/specs/ui-layout-and-state.md`, `.project-info/adr/0004-state-machine-update-effects.md`.
- **Changes:**
  - `Cargo.toml`, `crates/clifexp/Cargo.toml`: added `unicode-segmentation = "1.14.0"` and `unicode-width = "0.2.3"` (user-approved).
  - `crates/clifexp/src/state/cli.rs`, `mod.rs`, `types.rs`: extracted `CliState` with grapheme-cluster cursor movement, `Backspace`/`Delete`, `Ctrl+W`/`Ctrl+U`/`Ctrl+K`, newline-normalizing `paste()`, prefix-filtered session history with consecutive-duplicate suppression, and `cursor_display_width()`.
  - `crates/clifexp/src/event.rs`, `main.rs`, `state/update.rs`: added `Effect::RunCommand(String)` with stub executor registration, wired all `Focus::Cli` editing keys and bracketed paste, and added unit tests.
  - `crates/clifexp/src/ui/cli.rs`, `ui/tests.rs`, `ui/snapshots/clifexp__ui__tests__cli_long_input_scrolls_100x30.snap`: implemented display-width/grapheme horizontal scrolling, cursor positioning, and snapshot/unit tests.
- **Next:** Retired to `.project-info/tasks/completed/`; activate T015.
