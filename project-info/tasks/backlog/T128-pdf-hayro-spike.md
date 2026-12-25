# [T128] Spike: hayro PDF rendering against the fixture corpus

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.6: PDF Page View & Printing)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: docs.rs/hayro 0.10, docs.rs/hayro-interpret 0.10, docs.rs/vello_cpu
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md §3, project-info/specs/quality-and-nfr.md §1 and §4;
  project-info/adr/0027 §1 (gate), project-info/adr/0010, project-info/adr/0011
- **Depends on:** T056 (fixture corpus, `PdfBackend`)
- **Status:** Backlog (adr/0027 accepted 2026-12-25)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Before any UI work, prove that hayro is good enough (adr/0027 §1 gate): render the T056 corpus, measure, and check the
static TUI build and its size.

## Acceptance Criteria
- [ ] `PdfRaster` trait and hayro implementation in `clifexp-render`, with `catch_unwind` and a per-page timeout; a
      placeholder result for a failed page
- [ ] Every fixture in `crates/clifexp-render/tests/fixtures/pdf/` renders at 1× and 2×; results table (pages, failures,
      first page and median page time in a release build, peak RSS) in previews-and-renderers.md
- [ ] Gate decided: at most 2 of the 9 unencrypted fixtures fail (`encrypted.pdf` keeps its error) and the median first page is under 500 ms at 1×; otherwise stop and
      draft the pdfium-render ADR for the PO
- [ ] `cargo deny` passes; `clifexp-tui` still builds static for both musl targets with `check-static.sh`; its size stays
      under 15 MiB (the size before and after recorded in quality-and-nfr.md §4)
- [ ] Golden test: PNG hashes or a small-image comparison for 3 fixtures at a fixed scale, so later hayro updates show
      up in review

## Implementation Steps
- [ ] Add hayro behind the trait
- [ ] Corpus run and measurements
- [ ] Static build and size check
- [ ] Record results and the gate decision

## Session Notes & Progress Ledger
_No sessions yet._
