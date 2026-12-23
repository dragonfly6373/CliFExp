# [T101] Background `&` execution with status-bar progress

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T101-background-ampersand
- **Parent Plan:** [project-info/plans/v2.0-concurrency-layouts.md] (Phase 11: Jobs & Split Layouts)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/command-language.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0003-concurrency-std-threads-channels.md
- **Depends on:** T100
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Remove the `&` gate. A list ending in `&` is enqueued as a job (`[job n] started`), the status line shows a compact job indicator with % or a spinner, the explorer refreshes on completion,
and a completion/failure message is posted.

## Acceptance Criteria
- [ ] Gate test: a 5 GB background `cp -r` keeps the replay p99 latency < 16 ms (via T061)
- [ ] Progress is accurate to ±5% at 25/50/75% checkpoints
- [ ] Two concurrent jobs display correctly (snapshot)

## Implementation Steps
- [ ] Executor path for background lists
- [ ] Status-bar job segment
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
