# [T051] StyledDoc model and DocViewer widget

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T051-styleddoc-and-viewer
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Tabs)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/architecture.md, project-info/specs/previews-and-renderers.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0009-document-render-pipeline-styleddoc.md, project-info/adr/0020-desktop-gui-egui-eframe.md
- **UI Design Reference:** project-info/ui-design/png/4_document_preview.png, project-info/ui-design/PencilDesign.epgz
- **Depends on:** T017, T043
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Define `StyledDoc` in `clifexp-render` (architecture.md §7) and build the Desktop `DocViewer` widget (`egui::text::LayoutJob`) supporting both the floating document preview overlay (`project-info/ui-design/png/4_document_preview.png`: dimmed backdrop, rich body, right-hand `CONTENTS` TOC sidebar, yellow/orange search highlights, footer `j / k scroll · / find · n / N next / previous match · t open in tab · Esc close preview` + `Line l / total · pct%`, `PREVIEW` purple status badge) and full document tabs (`t` promotes preview to tab). Keep a thin `ratatui` adapter for `clifexp-tui`.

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
