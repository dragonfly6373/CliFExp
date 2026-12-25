# [T129] PDF page view in desktop document windows and the preview pane

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.6: PDF Page View & Printing)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: docs.rs/hayro, egui 0.38 `TextureHandle`, `ScrollArea::show_viewport`
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md §1.1 and §3, project-info/specs/ui-layout-and-state.md
  (document window), project-info/specs/product-scope.md §4; project-info/adr/0027 §2, project-info/adr/0023, project-info/adr/0010
- **UI Design Reference:** project-info/ui-design/png/6_document_window.png, png/7_document_window_source_view_and_menu.png;
  a new Pencil page for the PDF page view, reviewed by the PO before coding
- **Depends on:** T128 (gate passed), T074, T056
- **Status:** Backlog (adr/0027 accepted 2026-12-25)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Make PDFs readable as real pages on the desktop: Page view as the default in document windows, with zoom, rotation,
page navigation, outline or thumbnails, and a first-page image in the preview pane (adr/0027 §2).

## Acceptance Criteria
- [ ] Pencil page for the PDF window (Page view, footer page box, CONTENTS outline and thumbnails) reviewed by the PO
- [ ] PDF view modes `Page | Text` through `v` / `:view`; Page is the default for PDFs; the header switch shows both
- [ ] Continuous scroll with page gaps; only visible pages ±1 are rendered, on the worker; LRU cache within 256 MB; the
      UI never blocks (a page shows a placeholder until it arrives)
- [ ] Zoom: Fit Width (default), Fit Page, 25–400%; `+`/`=`, `-`, `0` (cycles fits), `Ctrl`+wheel, `:zoom in|out|width|page|<n>%`;
      the scroll position stays on the same page point across zoom; zoomed renders stay within the texture limit
- [ ] Rotate with `R` / `:rotate`; `r` stays Reload
- [ ] Footer `Page [ n ] / N` with an editable box; `]`/`[`, `:page N`, `Home`/`End`
- [ ] CONTENTS (`t`): the PDF outline (lopdf `/Outlines`) when present, else page thumbnails; click or `Enter` jumps
- [ ] `/` search runs on the text layer and jumps to the match's page; Text view behaves as in v1.0
- [ ] Preview pane: first page image at pane width with *Open to read the rest*
- [ ] A failed page shows the placeholder and the Text-view hint; encrypted PDFs keep the v1.0 error
- [ ] Tests: core view-mode and zoom/page state (update() tests), outline parsing, the cache budget; real-window X11
      screenshots of a corpus PDF in both themes; idle CPU 0 with a PDF window open
- [ ] Specs and generated docs updated; product-scope §4 non-goal amended (OCR stays out)

## Implementation Steps
- [ ] Pencil page and PO review
- [ ] Core: PDF view mode, zoom and rotation state, page requests, outline
- [ ] Render worker: page requests and cache
- [ ] Desktop: page canvas, footer, CONTENTS outline and thumbnails, preview pane
- [ ] Tests, screenshots, specs, gate

## Session Notes & Progress Ledger
_No sessions yet._
