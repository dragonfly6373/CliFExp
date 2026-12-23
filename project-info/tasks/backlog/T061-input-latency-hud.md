# [T061] Input-latency HUD and keystroke replay

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T061-input-latency-hud
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 6: Hardening & Release)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/quality-and-nfr.md; —
- **Depends on:** T011, T024
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Add the `perf-hud` cargo feature: timestamp each key event at the input thread, measure until the draw flush, show p50/p99 in a corner overlay, and dump a CSV on exit.
Add a replay mode (`--replay keys.txt`) that injects a scripted 1,000-keystroke session against the 10k fixture.

## Acceptance Criteria
- [ ] Replay on Linux release shows p99 < 16 ms (results in notes, plus Windows/macOS when available)
- [ ] The feature is compiled out by default (zero cost; verify the symbol is absent)

## Implementation Steps
- [ ] Implement the timing plumbing behind the feature flag
- [ ] Implement the replay input source
- [ ] Measure and record

## Session Notes & Progress Ledger
_No sessions yet._
