# [T054] Markdown renderer and TOC panel

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T054-renderer-markdown-toc
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/pulldown-cmark
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0009-document-render-pipeline-styleddoc.md
- **Depends on:** T053
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement the Markdown → StyledDoc renderer per previews-and-renderers.md §3 (headings, emphasis, lists, tasklists, quotes, code fences via the T053 highlighter,
tables with box drawing and wrapping, links, image placeholders, footnotes) and the outline. Add the TOC side panel (`:toc` / `t`) with Tab focus switching and Enter-to-jump, shared with HTML.

adr/0023: the TOC panel lives in document windows on the desktop (shown when the window is at least 720 px wide, toggled with `t`) and in TUI document tabs; the preview pane has no TOC. Keep each line's source line for T069.

## Acceptance Criteria
- [ ] Golden snapshots for the README fixture at widths 60, 100 and 160 (tables shrink and wrap correctly)
- [ ] TOC snapshot plus update() tests for the TOC focus, `j`/`k` and Enter jump
- [ ] A CommonMark spec smoke test: rendering all spec examples never panics

## Implementation Steps
- [ ] Implement the event-stream renderer with a style stack
- [ ] Implement the table layout algorithm
- [ ] Implement the TOC panel widget and state
- [ ] Goldens and tests

## Session Notes & Progress Ledger
_No sessions yet._
