# [T051] StyledDoc model and DocViewer widget

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T051-styleddoc-and-viewer
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/architecture.md, project-info/specs/previews-and-renderers.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0009-document-render-pipeline-styleddoc.md, project-info/adr/0020-desktop-gui-egui-eframe.md, project-info/adr/0023-document-preview-surfaces-and-view-modes.md
- **UI Design Reference:** project-info/ui-design/png/4_document_in_preview_pane.png, project-info/ui-design/png/6_document_window.png, project-info/ui-design/PencilDesign.epgz (pages 4–7)
- **Depends on:** T017, T043
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Define `StyledDoc` in `clifexp-render` (architecture.md §7) and build the Desktop `DocViewer` widget (`egui::text::LayoutJob`) with its `DocView` state (document, view mode, scroll anchor, search, TOC visibility). Per adr/0023 (accepted 2026-12-24) there is no floating document overlay and no document tab on the desktop: the viewer is hosted by the preview pane (a peek that follows the Explorer cursor) and by document windows (T074). The window content follows `project-info/ui-design/png/6_document_window.png`: rich body, right-hand `CONTENTS` TOC, yellow/orange search highlights, footer hints and `Line l / total · pct%`. Keep a thin `ratatui` adapter for `clifexp-tui`, where documents keep opening in tabs (adr/0023 §Decision 6).

## Acceptance Criteria
- [ ] Snapshots of a synthetic StyledDoc at 100×30: top, middle, bottom, status line
- [ ] Resize test: the anchor line stays the first visible line after a re-render at a different width
- [ ] Plain-text renderer (a trivial StyledDoc from text) used by the Output tab
- [ ] `DocView` is one value per host (pane, window, TUI tab); a window opened from the pane starts from the pane's view mode (`update()` test)
- [ ] A `windows_supported` capability in core: when set (desktop), `Enter`, `:open`, `:tab <file>` and `:tabnew <file>` on a document emit an open-window intent (stubbed until T074); when unset (TUI), they open a tab as today
- [ ] The desktop renders document tabs nowhere; the TUI document tab renders through the ratatui adapter
- [ ] `StyledDoc` lines carry their source line (needed by T069's view-mode switch)

## Implementation Steps
- [ ] Model types plus a `Debug`-dump format for golden tests
- [ ] Viewer widget, scroll state and status
- [ ] Resize debounce (100 ms)
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
