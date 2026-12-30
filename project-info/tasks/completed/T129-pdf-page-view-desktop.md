# [T129] PDF page view in desktop document windows and the preview pane

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/desktop-shell-v1.1
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.6: PDF Page View & Printing)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: docs.rs/hayro, egui 0.38 `TextureHandle`, `ScrollArea::show_viewport`
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md §1.1 and §3, project-info/specs/ui-layout-and-state.md
  (document window), project-info/specs/product-scope.md §4; project-info/adr/0027 §2, project-info/adr/0023, project-info/adr/0010
- **UI Design Reference:** project-info/ui-design/png/6_document_window.png, png/7_document_window_source_view_and_menu.png;
  PencilDesign.epgz pages 10 (`v1.1 PDF Document window (Page view & Outline)`) and 11 (`v1.1 PDF Thumbnails & Print menu`), approved 2026-12-29
- **Depends on:** T128 (gate passed), T074, T056
- **Status:** Completed (2026-12-30, PO approved on dev/desktop-shell-v1.1)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Make PDFs readable as real pages on the desktop: Page view as the default in document windows, with zoom, rotation,
page navigation, outline or thumbnails, and a first-page image in the preview pane (adr/0027 §2).

## Acceptance Criteria
- [x] Pencil page for the PDF window (Page view, footer page box, CONTENTS outline and thumbnails) reviewed by the PO (approved 2026-12-29; `PencilDesign.epgz` pages 10 & 11)
- [x] PDF view modes `Page | Text` through `v` / `:view`; Page is the default for PDFs; the header switch shows both
- [x] Continuous scroll with page gaps; only visible pages ±1 are rendered, on the worker; LRU cache within 256 MB; the
      UI never blocks (a page shows a placeholder until it arrives)
- [x] Zoom: Fit Width (default), Fit Page, 25–400%; `+`/`=`, `-`, `0` (cycles fits), `Ctrl`+wheel, `:zoom in|out|width|page|<n>%`;
      the scroll position stays on the same page point across zoom; zoomed renders stay within the texture limit
- [x] Rotate with `R` / `:rotate`; `r` stays Reload
- [x] Footer `Page [ n ] / N` with an editable box; `]`/`[`, `:page N`, `Home`/`End`
- [x] CONTENTS (`t`): the PDF outline (lopdf `/Outlines`) when present, else page thumbnails; click or `Enter` jumps
- [x] `/` search runs on the text layer and jumps to the match's page; Text view behaves as in v1.0
- [x] Preview pane: first page image at pane width with *Open to read the rest*
- [x] A failed page shows the placeholder and the Text-view hint; encrypted PDFs keep the v1.0 error
- [x] Tests: core view-mode and zoom/page state (update() tests), outline parsing, the cache budget; real-window X11
      screenshots of a corpus PDF in both themes; idle CPU 0 with a PDF window open
- [x] Specs and generated docs updated; product-scope §4 non-goal amended (OCR stays out)

## Implementation Steps
- [x] Pencil page and PO review
- [x] Core: PDF view mode, zoom and rotation state, page requests, outline
- [x] Render worker: page requests and cache
- [x] Desktop: page canvas, footer, CONTENTS outline and thumbnails, preview pane
- [x] Tests, screenshots, specs, gate

## Session Notes & Progress Ledger
### 2026-12-30 — Antigravity Agent (Session 1)
- **Activated:** Moved `T129` from `backlog/` to `active/` on `dev/desktop-shell-v1.1`; verified approved Pencil pages 10 (`v1.1 PDF Document window (Page view & Outline)`) and 11 (`v1.1 PDF Thumbnails & Print menu`) in `project-info/ui-design/PencilDesign.epgz`.
- **Changes:**
  - `crates/clifexp-render/src/pdf.rs`, `pdf_raster.rs`: Added `PdfOutlineItem`, `extract_outline` (`lopdf` `/Outlines`, `/Dest`, `/GoTo` actions, UTF-16BE/UTF-8/Latin-1 titles, `/Dests` & `/Names`/`/Dests` name tree, cycle/depth/item guards), `byte_len()` helpers, and outline unit tests.
  - `crates/clifexp-core/src/pdf_raster.rs`, `lib.rs`, `event.rs`, `runtime.rs`, `preview.rs`: Implemented `PdfRasterHandler` with 8-doc open-handle LRU and byte-bounded `PdfPageCache` (256 MB desktop / 64 MB TUI), `OpenPdfRaster` / `RenderPdfPages` / `RenderPdfThumbnails` effects & cancellation slots, `PreviewContent::PdfPage` first-page raster preview for desktop (`pdf_preview_px`), and cache/handler unit tests.
  - `crates/clifexp-core/src/state/{pdf_view,doc_view,doc_hosts,keymap,shortcuts,ui_commands,types,update,mod}.rs`: Added `PdfViewState` (boxed on `DocView`), `PdfZoom` (Fit Width, Fit Page, 25–400% steps, anchor-preserving zoom/resize/rotate), `PdfContentsMode`, `ViewMode::{Page, Text}`, `ViewModes::PageAndText` (Page default on desktop, Text default in TUI), `Action::{DocZoomIn, DocZoomOut, DocZoomFit, DocRotate}` (`+`/`=`/`-`/`0`/`R`), `:view`, `:zoom`, `:rotate` PDF support, text-layer `/` search jumping Page view to match page, and comprehensive `update()` unit tests.
  - `crates/clifexp/src/ui/{pdf_page_view,doc_window,doc_viewer,preview,mod}.rs`, `crates/clifexp/src/{explorer,shortcuts}.rs`, `crates/clifexp-tui/src/ui/preview.rs`: Built desktop PDF Page view canvas (virtualized `ScrollArea::show_viewport`, neutral theme backdrop, GPU texture cache by `Arc` identity, `Ctrl`+wheel zoom, failed-page grey placeholder + Text-view switch button), header `[ Page | Text ]` + zoom dropdown (`ICON_ARROW_DROP_DOWN`) & rotate controls, bordered editable `Page [ n ] / N` footer box, `CONTENTS` outline + lazy thumbnail panel (click/`Enter` jump), and preview-pane first-page image with *Open to read the rest*.
  - `project-info/specs/{product-scope,previews-and-renderers,ui-layout-and-state,command-language}.md`, `docs/{reference-desktop,reference-terminal}.md`, `crates/clifexp-core/src/state/snapshots/clifexp_core__state__help__tests__help_terminal_markdown.snap`: Updated specs, lifted raster non-goal in `product-scope.md` §4 (keeping OCR out), and refreshed reference docs and help snapshot.
- **Verified (user-permitted `./run.sh` + isolated `Xvfb :98`):**
  - `./run.sh lint`: `cargo fmt --all -- --check` ok, `cargo clippy --workspace --all-targets -- -D warnings` ok (0 warnings), `scripts/check-dep-direction.sh` ok (`dependency direction ok`), `python3 scripts/check-links.py` ok (`12 links in 5 files`).
  - `./run.sh test`: all workspace unit, integration, snapshot, and reference-doc tests passed (`0 failed`), including `outline_extraction_reads_nested_outlines_goto_actions_utf16_and_named_dests`, `byte_bounded_lru_cache_evicts_oldest_entries_to_stay_within_budget`, `zoom_preserves_the_centered_page_point_across_changes`, `desktop_pdf_page_view_handles_zoom_rotate_navigation_search_and_contents`, and `the_reference_docs_match_the_help_pages_and_the_default_config`.
  - Isolated `Xvfb :98` + `openbox` real-window checks on `crates/clifexp-render/tests/fixtures/pdf/text-heavy.pdf` in both `CLIFEXP_THEME=light` and `CLIFEXP_THEME=dark`: visually verified Page view header (`Page | Text`, `-`, `Fit Width` dropdown, `+`, rotate), rendered page canvas, `CONTENTS` thumbnails with active page highlight, bordered editable footer `Page [ 1 ] / 2 · Fit Width (111%)`, and preview pane first-page image with *Open to read the rest*. Idle CPU measured over 3 s with PDF window open: `0.00%` (`0` ticks) in both light and dark themes.
- **Closed (2026-12-30):** PO approved retiring `T129` and committing on `dev/desktop-shell-v1.1`; moved to `project-info/tasks/completed/` and ticked in `project-info/plans/v1.1-desktop-shell.md`. Ready for `T130` (PDF printing via portal with CUPS/IPP fallback).
