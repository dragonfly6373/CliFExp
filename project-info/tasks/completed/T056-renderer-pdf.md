# [T056] PDF renderer, `:page`, `:export txt`

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/pdf-extract, docs.rs/lopdf
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md; project-info/adr/0010-pdf-text-extraction.md
- **Depends on:** T051
- **Status:** Done (2026-12-25)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement per-page PDF text extraction behind a `PdfBackend` trait (pdf-extract), with catch_unwind, a 15 s soft timeout with partial results, encrypted-PDF errors,
paragraph re-flow, page separators and `pages[]`. Add `:page <n>`, `]`/`[`, the `page p/P` status segment and `:export txt [path]` (with overwrite confirmation). Build a 10-PDF quality corpus.

adr/0023: on the desktop `]`/`[` work in the document window, `:page` and `:export txt` typed in the main window act on the most recently focused document window, and the window's `⋮` menu has Export as Text…; the TUI is unchanged.

## Acceptance Criteria
- [x] The corpus (text-heavy, multi-column, CJK, scanned/no text, encrypted, broken xref, large 300+ pages, forms, ligatures, rotated) is documented with a pass/limitation note each
- [x] The large PDF shows page 1 progressively (partial-result events) or within 2 s
- [x] A panicking/broken PDF yields an error tab body and the app keeps running (test)
- [x] `:export txt` output equals the plain text of the StyledDoc (test)

## Implementation Steps
- [x] Implement PdfBackend + pdf-extract adapter with per-page extraction
- [x] Implement the timeout and partial streaming via multiple AppEvents
- [x] Implement the page navigation and export commands
- [x] Corpus and tests

## Session Notes & Progress Ledger
### 2026-12-25 (Claude Code, Opus 5.5, dev/init_app)
- **Verified:**
  - Gate passed: fmt, clippy `-D warnings`, 730 tests, dep direction, terminal restore, cargo deny.
  - Render: unit tests for re-flow, wrap, separators, page starts and failed pages; `tests/pdf_corpus.rs` (8 tests) over the 10-file corpus, documented in `tests/fixtures/pdf/README.md` with a pass or limitation note each.
  - Core: `stream_pdf` sends a partial result after page 1 and then a final one; the timeout keeps the pages so far with its notice; a panicking page becomes a failed page, every page failing or a broken file is an error body, cancel stops it; the real `large.pdf` and `encrypted.pdf` through `start_render`.
  - `update()` tests: `]` / `[` / `:page n|+k|-k` in a TUI tab; a partial render shows its banner and keeps the old source; `:export txt` sends the document's `plain_text()`, asks before overwriting, `y` overwrites, other answers cancel; the Output tab exports to `output.txt`; non-PDF documents are refused.
  - Pane peek test: first 3 pages, truncated when pages remain.
  - Real apps (Linux X11): TUI `large.pdf` (320 pages) shows its first pages at once, `]` and `:page 300` (status `page 300/320`), `:export txt` wrote 1279 lines, a second export asked and `y` overwrote it. Desktop: the pane peek shows 3 pages and `Open to read the rest`; the window shows the page rules and `Page 3 / 320` in its footer after `]` `]`; `:export txt` from the main window wrote the file, and the overwrite prompt appeared in the window footer and `y` answered it.
- **Changes:**
  - Dependencies: `lopdf` 0.42 (no default features), `pdf-extract` 0.12.1, `unicode-normalization` 0.1.
  - `clifexp_render::pdf`: `PdfBackend` / `PdfPages`, `PdfExtract` (per-page `output_doc_page`, `catch_unwind`, NFKC, encrypted-file error), `PageText` encode/decode, re-flow, wrap, `── page n ──` separators, `layout` with `pages[]`.
  - Core: `stream_pdf` (partial results every 400 ms, 15 s timeout, 256 MB cap), the `clifexp-pdf-text` snapshot so a resize re-lays out without extracting, `RenderedDoc.notice` / `partial`, the extraction banner; `DocView` page position, go-to and step; `:page`, `]` / `[`, `:export txt [path]` with `ExportTextHandler`, the `Exported` / `ExportExists` events and the overwrite confirm (also answered from a document window); PDF pane peek (32 MB, 3 pages, 2 s).
  - TUI: `page p/P` status segment. Desktop: `Page p / P` and the confirm prompt in the window footer, `] / [ page` hint, the `⋮` Export as Text… item for PDFs.
  - Specs: previews-and-renderers (PDF renderer as built, pane peek), command-language (`:page`, `:export txt`), ui-layout-and-state (window menu).
- **Deviations:**
  - Export as Text… in the window menu writes to the default path (`<name>.txt` beside the PDF); there is no save dialog.
  - The exported text includes the `── page n ──` separators, since it equals the document's plain text.
  - The Output tab can export too (command-language promised it); its default is `output.txt` in the Explorer folder.
  - Corpus limits: scanned pages have no text (no OCR); a broken cross-reference table is an error (lopdf does not rebuild it); form field values and some labels are missing; rotated pages lose line breaks.
  - A resize while a PDF is still extracting starts the extraction again (the snapshot exists only after the final result).
  - `cargo deny` warns about a second `euclid` version pulled in by pdf-extract; it is a warning only.
- **Next:** T057.
