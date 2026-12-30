# PDF quality corpus (T056, adr/0010)

Ten small PDFs that track how well `pdf-extract` 0.12.1 (through `clifexp_render::pdf::PdfExtract`) reads common kinds of
files. `tests/pdf_corpus.rs` checks the result noted for each one. The sources are in `src/`; they were made on Linux on
2026-12-25 with the tools named below.

| File | Kind | How it was made | Result |
|---|---|---|---|
| `text-heavy.pdf` | Text-heavy, 2 pages, headings and paragraphs | Chrome `--print-to-pdf` from `src/text-heavy.html` | **Pass.** Both pages, paragraphs re-flow. Some word gaps come out as two spaces. |
| `multi-column.pdf` | Two CSS columns | Chrome from `src/multi-column.html` | **Pass, with a limitation.** The left column comes before the right one. A wrapped line followed by a capitalised word (`met on` / `Tuesday`) starts a new paragraph, because reflow joins only lines that continue in lowercase, which keeps titles apart (golden: `pdf_golden__multi_column_at_80_columns`). |
| `cjk.pdf` | Japanese, Chinese and Korean | Chrome from `src/cjk.html` (Noto Serif CJK JP) | **Pass after NFKC.** The font maps some ideographs to Kangxi radicals (⽇ for 日); NFKC normalisation restores them. |
| `scanned.pdf` | One page that is only an image | ImageMagick from a rendered PNG | **Limitation.** There is no text layer and no OCR, so the page shows `(no text on this page)`. |
| `encrypted.pdf` | RC4 with a user password | Ghostscript `-sUserPassword` from `text-heavy.pdf` | **Pass (error body).** `the PDF is encrypted with a password`. An owner-only password opens with the empty user password. |
| `broken-xref.pdf` | `startxref` points 37 bytes too far | `text-heavy.pdf` with the offset changed | **Pass (fallback xref recovery, T130).** `lopdf` rejects the broken trailer and `load_lopdf_doc` recovers both pages through `hayro_syntax`. |
| `large.pdf` | 320 pages, one paragraph each | Ghostscript from `src/large.ps` | **Pass.** Page 1 in about 30 ms and all pages in about 0.2 s (release); the view shows page 1 at once and fills in the rest. |
| `form.pdf` | AcroForm text fields and a checkbox | Ghostscript `pdfmark` from `src/form.ps` | **Limitation.** The title is extracted, but the field values and the labels after the first font change are missing. |
| `ligatures.pdf` | `fi`, `ffi`, `fl` ligatures | Chrome from `src/ligatures.html` (DejaVu Serif) | **Pass.** Ligatures come out as separate letters (`office`, `efficient`, `fluffy`). |
| `rotated.pdf` | Page with `/Rotate` | Chrome from `src/rotated.html`, `/Rotate` added and rewritten by Ghostscript | **Limitation.** The words are all there, but line breaks are lost (`Rotated PageThis page …`), so the page reads as one paragraph. |
