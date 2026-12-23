# [T070] Multi-selection model: Space, `:mark`/`:unmark`, visual markers

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T070-multi-selection
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 7: Selection, Variables & Chaining)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/globset
- **Local Specs & ADRs:** project-info/specs/command-language.md, project-info/specs/ui-layout-and-state.md, project-info/specs/configuration.md; project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T065
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Add a selection set of absolute paths to ExplorerState: `Space` toggles and moves down, `:mark <glob>`/`:unmark [glob]` act on the cwd, selected rows get a marker
and style, the status segment shows `sel n`, and the selection clears on `cd` unless `keep_selection_on_cd` is set (FR-2.3).

## Acceptance Criteria
- [ ] update() tests for toggle, mark/unmark globs, clear on cd, persistence across filter changes (selected-but-filtered items stay selected)
- [ ] Snapshot with selected rows
- [ ] Selection survives a reload, and entries deleted externally drop out of it

## Implementation Steps
- [ ] Extend the state and widget
- [ ] Implement the commands
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
