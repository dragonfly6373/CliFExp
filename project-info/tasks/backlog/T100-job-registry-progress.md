# [T100] Job registry and progress model

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T100-job-registry-progress
- **Parent Plan:** [project-info/plans/v2.0-concurrency-layouts.md] (Phase 11: Jobs & Split Layouts)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/architecture.md, project-info/specs/command-language.md; project-info/adr/0003-concurrency-std-threads-channels.md
- **Depends on:** T094
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Introduce `JobRegistry` (ids, command line, state, progress atomics `done/total` for bytes or files, start time, cancel token) on top of the worker pool, with an optional pre-scan to compute totals
for cp/mv/rm/tar/zip/du (FR-2.5 foundation).

## Acceptance Criteria
- [ ] Unit tests for state transitions (queued/running/done/failed/cancelled) and progress accuracy on a synthetic copy
- [ ] The pre-scan can be cancelled and doesn't block the start (progress shows `n files` until the total is known)

## Implementation Steps
- [ ] Registry types
- [ ] Progress hooks in the T035/T039 copy paths
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
