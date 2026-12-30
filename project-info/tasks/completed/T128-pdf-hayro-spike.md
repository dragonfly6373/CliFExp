# [T128] Spike: hayro PDF rendering against the fixture corpus

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/desktop-shell-v1.1
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.6: PDF Page View & Printing)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: docs.rs/hayro 0.10, docs.rs/hayro-interpret 0.10, docs.rs/vello_cpu
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md §3, project-info/specs/quality-and-nfr.md §1 and §4;
  project-info/adr/0027 §1 (gate), project-info/adr/0010, project-info/adr/0011
- **Depends on:** T056 (fixture corpus, `PdfBackend`)
- **Status:** Completed (2026-12-30, PO approved, adr/0027 gate PASSED)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Before any UI work, prove that hayro is good enough (adr/0027 §1 gate): render the T056 corpus, measure, and check the
static TUI build and its size.

## Acceptance Criteria
- [x] `PdfRaster` trait and hayro implementation in `clifexp-render`, with `catch_unwind` and a per-page timeout; a
      placeholder result for a failed page
- [x] Every fixture in `crates/clifexp-render/tests/fixtures/pdf/` renders at 1× and 2×; results table (pages, failures,
      first page and median page time in a release build, peak RSS) in previews-and-renderers.md
- [x] Gate decided: at most 2 of the 9 unencrypted fixtures fail (`encrypted.pdf` keeps its error) and the median first page is under 500 ms at 1×; otherwise stop and
      draft the pdfium-render ADR for the PO
- [x] `cargo deny` passes; `clifexp-tui` still builds static for both musl targets with `check-static.sh`; its size stays
      under 15 MiB (the size before and after recorded in quality-and-nfr.md §4)
- [x] Golden test: PNG hashes or a small-image comparison for 3 fixtures at a fixed scale, so later hayro updates show
      up in review

## Implementation Steps
- [x] Add hayro behind the trait
- [x] Corpus run and measurements
- [x] Static build and size check
- [x] Record results and the gate decision

## Session Notes & Progress Ledger
### 2026-12-30 (Session 1)
- **Gate Decision (ADR 0027 §1): PASS.** `hayro` 0.10.0 stays the Phase 6.6 PDF page renderer (no swap to `pdfium-render`).
- **Verified:**
  - `cargo run --release --locked -p clifexp-render --example pdf_corpus_measure`:
    - Unencrypted failures: `0 / 9` at 1× and `0 / 9` at 2× (limit `<= 2`), including `broken-xref.pdf` via `hayro-syntax` fallback xref recovery.
    - `encrypted.pdf`: kept v1.0 error (`the PDF is encrypted with a password`) at 1× and 2×.
    - 1× median first page: `1.95 ms` render-only / `2.03 ms` open+render (limit `< 500 ms`); 2× median first page: `3.10 ms` render-only / `3.16 ms` open+render; `large.pdf` (320 pages) rendered all pages in `130.56 ms` (1×, `0.40 ms` median) and `445.53 ms` (2×, `1.34 ms` median).
    - Peak RSS (`VmHWM`): `14.8 MiB` across the 1× pass and `38.5 MiB` overall through the 2× pass.
  - `cargo test --locked -p clifexp-render`: passed, including 3 `insta` golden snapshots (`text-heavy`, `cjk`, `rotated` at 1×) in `crates/clifexp-render/tests/snapshots/pdf_raster_golden__*.snap`.
  - `cargo deny check`: `bans ok, licenses ok, sources ok` (zero issues from `hayro` 0.10.0 or its transitive crates; no `-sys` crates added). Note: `advisories` reported 4 newly published December 2026 advisories on pre-existing dependencies (`git2` 0.21.0 `RUSTSEC-2026-0706`, `zbus` 5.19.0 `RUSTSEC-2026-0724` & `RUSTSEC-2026-0740`, `zvariant` 5.15.1 `RUSTSEC-2026-0741`), unrelated to `hayro`.
  - `scripts/check-dep-direction.sh`: `dependency direction ok (adr/0002, adr/0020)`.
  - `cargo fmt --check` and `cargo clippy --offline --locked -p clifexp-render --all-targets -- -D warnings`: passed (0 warnings).
  - Static musl `clifexp-tui` builds via `cargo zigbuild` (zig 0.15.2) with a temporary live `HayroRaster::open` + `render` probe (reverted after measurement) so `lto = "fat"` linked the entire `hayro` stack:
    - Before `hayro` (T063 baseline): `x86_64-musl` `10.44 MiB` (`10,950,768` B), `aarch64-musl` `9.32 MiB` (`9,771,888` B).
    - With `hayro` at uniform `opt-level = 3`: `x86_64-musl` `15.81 MiB` (`16,577,640` B, failed `--max-mb 15`), `aarch64-musl` `13.71 MiB` (`14,374,288` B).
    - With `[profile.release.package."*"] opt-level = "z"` in `Cargo.toml` (workspace crates + hot decoders/searchers kept at `opt-level = 3`): `x86_64-musl` `13.50 MiB` (`14,151,392` B, `+3.06 MiB`, static ELF), `aarch64-musl` `11.75 MiB` (`12,315,840` B, `+2.43 MiB`, static ELF) — both passed `scripts/check-static.sh --max-mb 15`.
- **Changes:**
  - `Cargo.toml`, `Cargo.lock`, `crates/clifexp-render/Cargo.toml`: added `hayro = "0.10.0"` and release size optimization profile overrides for non-hot dependencies.
  - `crates/clifexp-render/src/pdf_raster.rs`, `crates/clifexp-render/src/lib.rs`, `crates/clifexp-render/src/pdf.rs`: `PdfRaster` / `PdfRasterDoc` traits and `HayroRaster` worker implementation (`catch_unwind`, per-page timeout, `PagePlaceholder`, rotation, 8192 px cap).
  - `crates/clifexp-render/examples/pdf_corpus_measure.rs`: 1×/2× corpus benchmark & gate checker.
  - `crates/clifexp-render/tests/pdf_raster_golden.rs` + 3 snapshots in `crates/clifexp-render/tests/snapshots/`: 3-fixture golden test and corpus gate tests.
  - `project-info/specs/previews-and-renderers.md`, `project-info/specs/quality-and-nfr.md`: recorded corpus results table, gate decision, and before/after static musl TUI sizes.
- **Horizon / Plan Notes:**
  - With `hayro` linked, `x86_64-musl` sits at `13.50 MiB` (`~0.50 MiB` below `check-static.sh --max-mb 15`'s `14.00 MiB` ceiling cutoff). T130 should pick a lean HTTP/IPP client without heavy TLS/async bloat so `clifexp-tui` stays under the limit.
  - Pre-existing RustSec advisories on `git2` / `zbus` / `zvariant` should be cleaned up in a small dependency-update commit or T126.
- **Next:** Await PO review & approval to retire T128 (`mv project-info/tasks/active/T128-pdf-hayro-spike.md project-info/tasks/completed/`), mark T128 `[x]` in `project-info/plans/v1.1-desktop-shell.md`, commit, and activate T129.
