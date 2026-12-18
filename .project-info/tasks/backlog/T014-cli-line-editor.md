# [T014] CLI line editor: modes, editing keys, session history

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T014-cli-line-editor
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/unicode-segmentation, docs.rs/unicode-width
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/ui-layout-and-state.md; .project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T012, T013
- **Status:** Backlog

## Objective
Implement `CliState` editing per command-language.md §1: cursor movement by grapheme, the word/line kill keys, prefix-filtered
↑/↓ history (session only), paste handling (bracketed paste is inserted as-is, with newlines turned into spaces), and horizontal scrolling of long input.

## Acceptance Criteria
- [ ] Unit tests for every editing key, including multi-byte/wide characters (CJK, emoji) and cursor position by display width
- [ ] History: no consecutive duplicates; ↑ with the prefix `cp` only recalls lines starting with `cp`; editing a recalled line doesn't mutate history
- [ ] Enter in Command mode emits `Effect::RunCommand` (stub executor) with the raw line; in Filter mode Enter keeps the filter and returns focus
- [ ] Snapshot: a long input scrolls and keeps the cursor visible

## Implementation Steps
- [ ] Implement the grapheme-aware buffer (`String` + cursor byte index)
- [ ] Implement key handling in update() for `Focus::Cli`
- [ ] Render the cursor via `frame.set_cursor_position`
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
