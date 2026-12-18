# ADR 0010: PDF via pdf-extract text extraction on a worker with timeout and graceful failure

- **Status:** Accepted
- **Date:** 2026-12-18

## Context
FR-4.2 requires PDF text that can be scrolled and paginated, plus `:page` and `:export txt`. Pure-Rust PDF text extraction
is imperfect: complex fonts, encodings and layout ordering all cause trouble, and some files panic the extractor or are very slow.

## Decision
- Use `pdf-extract` (built on `lopdf`) and extract **per page** so `pages[]` boundaries are exact.
- Run it on a worker wrapped in `std::panic::catch_unwind`, with a 15 s soft timeout. Past the timeout the tab shows the pages
  extracted so far with a banner. Encrypted PDFs → an error body.
- Text is re-flowed into paragraphs with a heuristic (join lines without a terminal punctuation mark when the next line starts lowercase).
- Keep the extractor behind a `PdfBackend` trait so it can be swapped (for example for `pdfium-render`, which needs a shared library
  and therefore breaks NFR-4 unless bundled) via a superseding ADR.

## Consequences
- Some PDFs will render poorly. This is accepted for v1.0 and documented. A fixture corpus of 10 representative PDFs (T056) tracks quality.
