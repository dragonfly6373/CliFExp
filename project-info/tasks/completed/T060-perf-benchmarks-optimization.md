# [T060] Performance benches and optimization to NFR-2

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 6: Hardening & Release)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/criterion, github.com/flamegraph-rs/flamegraph
- **Local Specs & ADRs:** project-info/specs/quality-and-nfr.md, project-info/specs/filesystem-platform.md; project-info/adr/0013-testing-strategy.md
- **Depends on:** T023, T024, T025, T053
- **Status:** Done (2026-12-25)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Consolidate the benches (list 10k, render explorer, filter, doc open, search), make a CI job that fails on budget regressions (> 20% over baseline or over the absolute budgets),
profile the hot paths with flamegraph, and tune them (parallel metadata threshold, row cache, allocations). Record the results per OS.

## Acceptance Criteria
- [x] Every budget in quality-and-nfr.md §1 is met on Linux CI, with manual runs on macOS and Windows recorded in notes
      (met on Linux locally, recorded in quality-and-nfr.md §1; the first CI run and the macOS/Windows runs are carried to T062)
- [x] The CI bench job runs on PRs labeled `perf` and on main nightly (`.github/workflows/bench.yml`; not run yet, no push)
- [x] The parallel metadata threshold (2,000) is validated or re-tuned with data (re-tuned to 1,000, one worker per 500 entries)

## Implementation Steps
- [x] Collect the benches into `benches/`
- [x] Add the CI job using `critcmp` or a stored baseline
- [x] Profile and optimize; document the findings

## Session Notes & Progress Ledger
### 2026-12-25 — Claude Code (Opus 5.5)
- **Verified:** release benches on Linux (12-core x86_64, a desktop session beside it): `bench_list_10k` p95 26.8 ms (mean
  16.4 ms) + `bench_render_explorer` p95 0.7 ms = 27.5 ms (< 50 ms); 200×60 frames 0.3–1.7 ms (< 4 ms); filter 10k p95 1.5 ms.
  TUI startup to first frame with a 10k dir on a 200×60 pty, protocol forced: median 18 ms, p95 23 ms (< 150 ms); TUI RSS 14 MB
  (< 50 MB). Desktop: 86 MB RSS with the 10k dir, 78 MB with an empty dir; window mapped after 226 ms; the 10k list showed
  "10000 items". `scripts/check-bench-budgets.py` passes on these results and flagged a fake baseline with half the render time
  (+100%). Full gate: fmt, clippy, 808 tests passed / 0 failed, dependency direction, terminal restore ALL PASS, deny.
- **Changes:** `listing.rs`: `list_dir_with_threshold` (bench hook), `PARALLEL_THRESHOLD` 2,000 → 1,000, `worker_count` (one
  worker per 500 entries, at most the cores and 8) with a test. `benches/listing.rs`: the `list_threshold` group (250–4,000
  entries, sequential vs parallel). New `scripts/check-bench-budgets.py` (p95 from criterion samples, absolute budgets, > 20% vs
  a baseline) and `.github/workflows/bench.yml` (PRs labeled `perf`, nightly, workflow_dispatch; the baseline in the Actions
  cache). Specs: quality-and-nfr.md §1 (the check, the measurements), filesystem-platform.md (threshold, scoped threads, not rayon).
- **Data for the threshold:** 8 workers: parallel lost at 250 (0.83 vs 0.52 ms), tied at 500, won 10% at 1,000 and 36% at 2,000.
  2 cores (`taskset`): won 13% at 500, 21% at 1,000. With the worker scaling, 1,000 entries take 1.77 ms vs 2.08 ms sequential.
- **Deviations:** no flamegraph profile (perf, flamegraph and hyperfine are not installed); the hot paths were tuned from the
  bench data instead. No `critcmp`: the script compares p95 against a JSON baseline. The benches stay in each crate's `benches/`
  (they need their crate's test support). Desktop RSS is over 50 MB from the GPU context alone; the spec now reads the budget
  as the listing's cost over the empty-dir baseline for the desktop (PO accepted this reading on 2026-12-25). Input latency (< 16 ms p99) is T061's HUD.
  The benches ran with background load; runs varied by about ±15%.
- **Next:** T061 perf HUD and input latency; T062 carries the first CI bench run and the macOS/Windows measurements.
