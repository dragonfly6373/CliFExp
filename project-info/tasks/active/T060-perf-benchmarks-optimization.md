# [T060] Performance benches and optimization to NFR-2

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T060-perf-benchmarks-optimization
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 6: Hardening & Release)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/criterion, github.com/flamegraph-rs/flamegraph
- **Local Specs & ADRs:** project-info/specs/quality-and-nfr.md, project-info/specs/filesystem-platform.md; project-info/adr/0013-testing-strategy.md
- **Depends on:** T023, T024, T025, T053
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Consolidate the benches (list 10k, render explorer, filter, doc open, search), make a CI job that fails on budget regressions (> 20% over baseline or over the absolute budgets),
profile the hot paths with flamegraph, and tune them (parallel metadata threshold, row cache, allocations). Record the results per OS.

## Acceptance Criteria
- [ ] Every budget in quality-and-nfr.md §1 is met on Linux CI, with manual runs on macOS and Windows recorded in notes
- [ ] The CI bench job runs on PRs labeled `perf` and on main nightly
- [ ] The parallel metadata threshold (2,000) is validated or re-tuned with data

## Implementation Steps
- [ ] Collect the benches into `benches/`
- [ ] Add the CI job using `critcmp` or a stored baseline
- [ ] Profile and optimize; document the findings

## Session Notes & Progress Ledger
_No sessions yet._
