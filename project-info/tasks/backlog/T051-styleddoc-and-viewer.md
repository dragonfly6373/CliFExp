# [T051] StyledDoc model and DocViewer widget

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T051-styleddoc-and-viewer
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Tabs)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/architecture.md, project-info/specs/previews-and-renderers.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0009-document-render-pipeline-styleddoc.md, project-info/adr/0020-desktop-gui-egui-eframe.md, project-info/adr/0023-document-preview-surfaces-and-view-modes.md (proposed)
- **UI Design Reference:** project-info/ui-design/png/4_document_preview.png, project-info/ui-design/PencilDesign.epgz
- **Depends on:** T017, T043
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Define `StyledDoc` in `clifexp-render` (architecture.md §7) and build the Desktop `DocViewer` widget (`egui::text::LayoutJob`) supporting both the floating document preview overlay (`project-info/ui-design/png/4_document_preview.png`: dimmed backdrop, rich body, right-hand `CONTENTS` TOC sidebar, yellow/orange search highlights, footer `j / k scroll · / find · n / N next / previous match · t open in tab · Esc close preview` + `Line l / total · pct%`, `PREVIEW` purple status badge) and full document tabs (`t` promotes preview to tab). Keep a thin `ratatui` adapter for `clifexp-tui`.

adr/0023 (proposed, 2026-12-24): the viewer is hosted by four surfaces (preview pane peek, floating preview, tab, desktop window), each with its own `DocView` state (document, view mode, scroll anchor, search, TOC) that moves with the document between hosts. This task builds `DocView`, the floating preview (`Overlay::Document`, key context `DocumentPreview`, `t` to tab, `Esc`/`q` close) and tabs; T069 adds the view modes and the pane peek, T074 the window.

## Acceptance Criteria
- [ ] Snapshots of a synthetic StyledDoc at 100×30: top, middle, bottom, status line
- [ ] Resize test: the anchor line stays the first visible line after a re-render at a different width
- [ ] Plain-text renderer (a trivial StyledDoc from text) used by the Output tab
- [ ] `DocView` per host; promoting the floating preview to a tab keeps the scroll anchor, search and TOC state (`update()` test)
- [ ] `Enter` on a document opens the floating preview or a tab as decided in adr/0023 §Open Questions 1; `:open` follows the same rule and `:tab <file>` always opens a tab
- [ ] `StyledDoc` lines carry their source line (needed by T069's view-mode switch)

## Implementation Steps
- [ ] Model types plus a `Debug`-dump format for golden tests
- [ ] Viewer widget, scroll state and status
- [ ] Resize debounce (100 ms)
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
