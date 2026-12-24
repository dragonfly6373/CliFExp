# [T069] Formatted / Source view modes for Markdown and HTML, and the formatted preview-pane peek

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Tabs & Floating Document Preview)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: docs.rs/pulldown-cmark (source offsets), docs.rs/syntect, egui 0.38 `Button::selectable`
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md §1, §3; project-info/specs/ui-layout-and-state.md §1, §6; project-info/specs/configuration.md §1; project-info/adr/0009-document-render-pipeline-styleddoc.md, project-info/adr/0023-document-preview-surfaces-and-view-modes.md (proposed)
- **UI Design Reference:** project-info/ui-design/png/4_document_preview.png (viewer header); adr/0023 §Decision 2 and 4
- **Depends on:** T051, T053, T054, T055
- **Status:** Backlog (added at the user's request, 2026-12-24)
- **Touches:** `crates/clifexp-render/src/**`, `crates/clifexp-core/src/**`, `crates/clifexp-platform/src/config.rs`, `crates/clifexp/src/**`, `crates/clifexp-tui/src/**`, `project-info/specs/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Markdown and HTML documents can be read **Formatted** (the T054/T055 renderer) or as **Source** (the T053 code renderer with
line numbers) in every viewer, switching in place without losing the reading position. The desktop preview pane shows a capped
formatted peek of Markdown and HTML with a small toolbar (view switch, Open preview, Open in tab, Open in new window).

## Acceptance Criteria
- [ ] `DocView.mode: ViewMode { Formatted, Source }` per viewer host; only Markdown and HTML offer both (code/text: Source only, PDF: Formatted only, and no switch is drawn)
- [ ] Switch with the `Formatted | Source` segmented control in the viewer header and the pane toolbar, `v` in the floating preview, tabs and windows, and `:view formatted|source|toggle` (focused viewer, or the pane while the Explorer is active). `:view` on a format with one mode reports `only <mode> view is available`
- [ ] Switching keeps the first visible source line on top (source-line anchors on `StyledDoc` lines), re-runs an active search on the new text, and keeps the TOC working (Source mode jumps to the heading's source line)
- [ ] `preview.doc_view = "formatted" | "source"` (default `formatted`) in `configuration.md` and `PreviewConfig`, with parse and unknown-value tests. A viewer opened from another one inherits its mode
- [ ] Preview pane (desktop and TUI): Markdown and HTML render formatted at pane width, capped at 64 KB or 400 lines with a weak `Open to read the rest` footer, on the worker behind the existing debounce; stale renders are dropped (`ReqSlot`)
- [ ] Desktop pane header toolbar: the view switch plus **Open preview**, **Open in tab** and **Open in new window** (the last one is disabled until T074)
- [ ] HTML formatted view never fetches remote resources and strips `<script>`/`<style>` (test with a page that references remote CSS, JS and images)
- [ ] Tests: anchor mapping in both directions for the README and page.html fixtures, `update()` tests for `:view` and `v` in each context, the pane cap, the catalogue coverage test with the new keys. Real-window screenshots of both modes in the pane, the floating preview and a tab, dark and light

## Implementation Steps
- [ ] Renderer: keep the source line of every `StyledDoc` line (Markdown via pulldown-cmark offsets, HTML via the heading/block pre-pass, code 1:1)
- [ ] Core: `ViewMode`, `DocView.mode`, `:view`, `v` bindings, mode inheritance, config key
- [ ] Desktop: segmented control, pane peek and toolbar; TUI: pane peek and `v`
- [ ] Specs: previews-and-renderers.md §3, ui-layout-and-state.md §1/§6, configuration.md §1
- [ ] Tests, clippy, fmt, screenshots

## Session Notes & Progress Ledger
_No sessions yet._
