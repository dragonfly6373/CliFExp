# [T051] StyledDoc model and DocViewer widget

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T051-styleddoc-and-viewer
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 5: Document Tabs)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/architecture.md, .project-info/specs/previews-and-renderers.md, .project-info/specs/ui-layout-and-state.md; .project-info/adr/0009-document-render-pipeline-styleddoc.md
- **Depends on:** T017
- **Status:** Backlog

## Objective
Define `StyledDoc` in `clifexp-render` (architecture.md §7) and the `DocViewer` widget plus scroll handling in the binary (j/k, Ctrl+D/U, PgUp/PgDn, Space, gg/G).
Map SStyle to ratatui styles (honoring NO_COLOR and 16-color vs truecolor). Add the status segment `TAB i/n · Kind · Line l/total (pct%)` and debounced re-render on resize with anchor-preserving scroll.

## Acceptance Criteria
- [ ] Snapshots of a synthetic StyledDoc at 100×30: top, middle, bottom, status line
- [ ] Resize test: the anchor line stays the first visible line after a re-render at a different width
- [ ] Plain-text renderer (a trivial StyledDoc from text) used by the Output tab

## Implementation Steps
- [ ] Model types plus a `Debug`-dump format for golden tests
- [ ] Viewer widget, scroll state and status
- [ ] Resize debounce (100 ms)
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
