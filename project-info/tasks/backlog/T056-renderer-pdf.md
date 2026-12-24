# [T056] PDF renderer, `:page`, `:export txt`

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T056-renderer-pdf
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/pdf-extract, docs.rs/lopdf
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md; project-info/adr/0010-pdf-text-extraction.md
- **Depends on:** T051
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement per-page PDF text extraction behind a `PdfBackend` trait (pdf-extract), with catch_unwind, a 15 s soft timeout with partial results, encrypted-PDF errors,
paragraph re-flow, page separators and `pages[]`. Add `:page <n>`, `]`/`[`, the `page p/P` status segment and `:export txt [path]` (with overwrite confirmation). Build a 10-PDF quality corpus.

adr/0023: on the desktop `]`/`[` work in the document window, `:page` and `:export txt` typed in the main window act on the most recently focused document window, and the window's `⋮` menu has Export as Text…; the TUI is unchanged.

## Acceptance Criteria
- [ ] The corpus (text-heavy, multi-column, CJK, scanned/no text, encrypted, broken xref, large 300+ pages, forms, ligatures, rotated) is documented with a pass/limitation note each
- [ ] The large PDF shows page 1 progressively (partial-result events) or within 2 s
- [ ] A panicking/broken PDF yields an error tab body and the app keeps running (test)
- [ ] `:export txt` output equals the plain text of the StyledDoc (test)

## Implementation Steps
- [ ] Implement PdfBackend + pdf-extract adapter with per-page extraction
- [ ] Implement the timeout and partial streaming via multiple AppEvents
- [ ] Implement the page navigation and export commands
- [ ] Corpus and tests

## Session Notes & Progress Ledger
_No sessions yet._
