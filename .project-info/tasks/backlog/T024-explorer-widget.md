# [T024] Explorer list widget: virtualized rows, columns, navigation

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T024-explorer-widget
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/ratatui/widgets/Table
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md; .project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T013, T015, T023
- **Status:** Backlog

## Objective
Render the explorer per ui-layout-and-state.md §3: badge/name/size/mtime/perms columns with responsive dropping, symlink display,
hidden toggle, and only the visible rows formatted. Implement the navigation keys (j/k, gg/G, Ctrl+D/U, PgUp/PgDn, l/Enter, h/Backspace, `~`, `.`, r/F5).

## Acceptance Criteria
- [ ] Snapshots: a normal dir; narrow widths 60/80/120 dropping columns; symlinks and broken links; empty dir (`(empty)`); error entries
- [ ] `bench_render_explorer` for 10k entries at 200×60 is < 4 ms
- [ ] update() tests for every navigation key, including clamping and scroll-follow behavior
- [ ] Entering a file calls the open-dispatch stub (completed in T028)

## Implementation Steps
- [ ] Implement the row formatting cache keyed by (width, sort, filter generation)
- [ ] Implement the widget using `Table` with a manual offset
- [ ] Implement the navigation in update()
- [ ] Snapshots and bench

## Session Notes & Progress Ledger
_No sessions yet._
