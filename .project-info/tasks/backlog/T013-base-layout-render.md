# [T013] Base layout render: tab bar, viewport, status line, CLI line

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T013-base-layout-render
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/ratatui/layout, docs.rs/ratatui/widgets/Tabs
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md; .project-info/adr/0004-state-machine-update-effects.md, .project-info/adr/0013-testing-strategy.md
- **Depends on:** T012, T004
- **Status:** Backlog

## Objective
Implement `draw(&AppState, &mut Frame)` for the four layout regions, the tab bar formatting/overflow rules, the status line
segment renderer (message override + levels) and the "Terminal too small" screen, all per ui-layout-and-state.md §1 and §5.

## Acceptance Criteria
- [ ] insta snapshots at 100×30 and 160×40 for: Explorer-only tabs, 5 tabs with overflow, error message, CLI focused (`: ` prompt with cursor), too-small (39×11)
- [ ] Messages expire after 4 s via Tick (unit test with injected clock)
- [ ] NO_COLOR env produces a style-free snapshot variant

## Implementation Steps
- [ ] Implement `ui/layout.rs`, `ui/tabbar.rs`, `ui/status.rs`, `ui/cli.rs`
- [ ] Inject a `Clock` trait into the state for testable expiry
- [ ] Write the snapshots

## Session Notes & Progress Ledger
_No sessions yet._
