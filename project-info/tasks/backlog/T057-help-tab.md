# [T057] Help tab generated from keymap and builtin registry

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T057-help-tab
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md, project-info/specs/command-language.md; —
- **Depends on:** T051, T040, T015, T068 (shared shortcut catalogue)
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `?` and `:help [cmd]`: generate a StyledDoc help page from the keymap tables and the builtin/UI command registries (summary, flags from clap), so the help never drifts
from the code. `:help cp` jumps to that command's section.

## Acceptance Criteria
- [ ] Golden snapshot of the help doc
- [ ] A test asserts every registered command and keymap entry appears in the help
- [ ] `:help unknown` gives an error message

## Implementation Steps
- [ ] Implement the help generator. The keymap section renders `clifexp_core::state::shortcuts::shortcut_catalogue()` (T068), so the Help tab, the desktop Shortcuts dialog and the TUI list the same keys
- [ ] Wire the commands and key
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
