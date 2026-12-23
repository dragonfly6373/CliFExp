# [T105] `:vsplit` side-by-side tabs with pane focus

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T105-vsplit-layout
- **Parent Plan:** [project-info/plans/v2.0-concurrency-layouts.md] (Phase 11: Jobs & Split Layouts)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md; project-info/adr/0004-state-machine-update-effects.md, project-info/adr/0009-document-render-pipeline-styleddoc.md
- **Depends on:** T094
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `:vsplit [n]` (alias `:split`, BRD v2.1 FR-4.4) per ui-layout-and-state.md §4.4: two panes (active tab + tab n or the previous one), `Ctrl+W` to switch focus, `:only` to leave, per-pane scroll and search,
re-render at half width, the tab bar showing both tabs as active (FR-4.4).

## Acceptance Criteria
- [ ] Snapshots at 100×30 and 160×40; the Explorer may be one of the panes
- [ ] update() tests for focus switching, closing a tab that is in a pane, and `:only`

## Implementation Steps
- [ ] Layout state
- [ ] Rendering
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
