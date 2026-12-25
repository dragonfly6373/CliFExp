# ADR 0027: PDF page view with hayro, and printing through the portal with a CUPS fallback

- **Status:** Accepted (PO decisions 2026-12-25, see §PO decisions)
- **Date:** 2026-12-25
- **Supersedes in part:** adr/0010 (PDF stays text-extracted for search and export; pages are now also rendered).
  **Follows:** adr/0011 (static TUI), adr/0023 (view modes, document windows), adr/0026 (OS integration without child
  processes). T129–T131 amend `product-scope.md` §4 (drops "no raster page rendering"), `previews-and-renderers.md` §3
  (PDF), `ui-layout-and-state.md` (document window and tab) and the generated key references.

## Context
v1.0 shows a PDF as reflowed text (adr/0010). Images, drawings, tables and page layout are lost, and nothing can be
printed. On 2026-12-25 the PO asked for a user-friendly, printable PDF viewer in v1.1.

Constraints:
- The TUI is a static musl binary (adr/0011, adr/0019). A renderer that needs a C or C++ library breaks it.
- The license is `MIT OR Apache-2.0`, so AGPL and GPL renderers (MuPDF, Poppler) are excluded.
- No shell and no child process (adr/0025, adr/0026).

| Option | Why it was or was not chosen |
|---|---|
| **hayro** 0.10 + `hayro-interpret` (Apache-2.0 OR MIT, pure Rust, CPU rendering through `vello_cpu`) | **Chosen.** Builds for every target, including static musl; no toolchain change; Rust 1.92 or newer (we use 1.100). Early-stage: knockout groups and non-embedded CID fonts are known gaps, and speed has not been tuned |
| pdfium-render 0.9 (MIT OR Apache-2.0, PDFium C++) | Best fidelity and speed, but PDFium must be shipped beside the app or linked statically per target, which breaks the single static TUI and adds several MB. Kept as the swap target behind the backend trait |
| MuPDF (`mupdf`) | AGPL |
| Poppler | GPL and a C toolchain |

## Decision

### 1. Rendering
- A `PdfRaster` backend trait in `clifexp-render`, beside adr/0010's `PdfBackend`, with a hayro implementation:
  - `page_count`;
  - page sizes in points;
  - `render(page, scale, rotation) -> Rgba` on a worker, guarded by `catch_unwind` and a per-page timeout.
- A page that fails to render shows a grey placeholder with `page N could not be drawn` and a hint that Text view may
  still work. Text extraction (`pdf-extract`) stays as it is for search, `:export txt` and Text view.
- Rendering is lazy: the visible pages ±1 at the current zoom are rendered. An LRU cache keyed by
  (page, scale, rotation) is bounded in bytes (default 256 MB desktop, 64 MB TUI).
- The PDF outline (`/Outlines`) is read with `lopdf`, which is already a dependency.
- **Gate:** T128 renders the T056 fixture corpus before any UI work. The swap to pdfium-render (a new ADR) is triggered if
  more than 2 of the 9 unencrypted fixtures fail to
  render (`encrypted.pdf` keeps its v1.0 error), or if the median first page takes more than 500 ms at 1× in a release
  build.

### 2. Page view (desktop default; PO decision 2)
- PDF documents get the view modes **Page | Text** through the existing `v` / `:view` toggle (adr/0023). Page is the
  default for PDFs on the desktop.
- **Layout:** continuous vertical scroll with page gaps, centred on a neutral background.
- **Zoom:**
  - Fit Width (the default), Fit Page, and 25–400% steps;
  - keys: `+`/`=` zoom in, `-` zoom out, `0` cycles Fit Width / Fit Page, and `Ctrl`+wheel;
  - `:zoom in|out|width|page|<n>%`;
  - the app-wide UI zoom (`Ctrl++`) is separate.
- **Rotate:** `R` (`:rotate`), because `r` is Reload in documents.
- **Navigation:**
  - the footer shows `Page [ 3 ] / 12`, and clicking the number edits it;
  - `]`/`[`, `:page N` and `Home`/`End` move between pages;
  - `j`/`k` and the wheel scroll.
- **CONTENTS panel** (`t`): the PDF outline when present, otherwise page thumbnails.
- **Search** (`/`) searches the text layer and jumps to the page of each match. Highlighting on the page image is a
  later step (it needs glyph positions from `hayro-interpret`).
- **Preview pane:** the first page as an image, with the existing *Open to read the rest* button.

### 3. Page view in the TUI (PO decision 3)
- TUI document tabs get the same Page | Text modes. Pages are drawn through the image path of adr/0008: kitty, iTerm2 or
  sixel protocols, and half blocks or ASCII otherwise.
- Text stays the default in the TUI: a reflowed page reads better than a half-block page. `v` switches to Page.
- One page at a time, fitted to the tab. `]`/`[` change pages; `+`/`-` zoom into the page and scroll it with `j`/`k`.
- Inside tmux, pages use half blocks, as images do today.

### 4. Printing (PO decision 4)
- **Print…** (`Ctrl+P`, `:print`) in the document window's ⋮ menu, in the entry menu for PDFs, and in the TUI as
  `:print`. It prints **the original PDF file**, unchanged.
- **Linux, first choice:** the XDG Desktop Portal `org.freedesktop.portal.Print` over `zbus` (already a dependency):
  1. `PreparePrint` shows the desktop's print dialog (printer, copies, page range, duplex).
  2. `Print` sends the file as a file descriptor, with the returned token.
  A cancelled dialog changes nothing.
- **Linux, fallback when no portal answers:**
  - CliFExp sends an IPP `Print-Job` with `document-format: application/pdf` to the local CUPS server
    (`ipp://localhost:631/printers/<name>`, or the socket in `CUPS_SERVER`), using the pure-Rust `ipp` crate
    (MIT/Apache-2.0).
  - CliFExp shows its own small dialog: the printer list from CUPS `Get-Printers` (the default printer first), copies, and
    a page range sent as `page-ranges`.
  - If CUPS is not reachable either, Print… is disabled with the reason `no print service (portal or CUPS)`.
  - The `ipp` client's HTTP stack is chosen in T130 after a `cargo deny` check; a blocking client on the command worker is
    preferred over an async runtime (A12: no `tokio` in the normal dependency graph).
- **TUI over SSH:** `:print` uses the same path on the machine where `clifexp-tui` runs. That is the server, not the user's
  desk, and the confirmation names the printer to make this clear.
- **Windows and macOS** printing lands with T127:
  - macOS: PDFKit `PDFDocument.printOperation` (the system panel with preview).
  - Windows: `PrintDlgEx`, then the pages rendered by hayro at the printer's DPI through GDI.
- **Testing:** printing is never sent to a real printer from automated runs. Tests use a fake print service, plus a local
  IPP stub that checks the request. Real printing is a manual check for the PO.

## Consequences
- The product-scope non-goal "no raster page rendering" is lifted for PDFs. OCR stays a non-goal.
- Page view depends on an early-stage renderer. The T128 gate, the per-page placeholder, Text view and the backend trait
  limit the damage, and the corpus results are recorded in previews-and-renderers.md.
- The binary sizes grow by hayro and its decoders. The TUI must stay under 15 MiB (quality-and-nfr §4); T128 measures it.
- Rendering memory is bounded by the cache budgets above; the T060 RSS readings are re-measured with a PDF open.

## PO decisions (2026-12-25)
1. Renderer: **hayro**.
2. **Page** is the default view for PDFs on the desktop.
3. The TUI gets the page view in v1.1.
4. Printing: the **portal, with a CUPS fallback**.
