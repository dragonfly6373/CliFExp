# [T026] Preview pane with debounce

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T026-preview-pane
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md, .project-info/specs/previews-and-renderers.md; .project-info/adr/0009-document-render-pipeline-styleddoc.md
- **Depends on:** T024, T028
- **Status:** Backlog

## Objective
Add the right-hand preview pane (≥ 100 columns, config `preview.enabled`/`min_width`). It shows a dir's children, the head of a text file
(plain in v1.0; it switches to highlighted once T053 lands), image dimensions/format, or metadata for other files. Loads are debounced by 80 ms and cancelled when stale.

## Acceptance Criteria
- [ ] Snapshots of each preview kind at 160×40. The pane is hidden at 99 columns
- [ ] Holding `j` down over 1,000 files triggers at most 1 preview load per 80 ms window (test with an injected clock)
- [ ] Reading previews never blocks the UI (loads go through Effect) and reads at most 64 KB

## Implementation Steps
- [ ] Add the `Effect::LoadPreview`/`AppEvent::PreviewLoaded` variants
- [ ] Implement the debounce via a scheduled deadline in state, checked on Tick plus a short-tick mode
- [ ] Implement the pane widget
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
