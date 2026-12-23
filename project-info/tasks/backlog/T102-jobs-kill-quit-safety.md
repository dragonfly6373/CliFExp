# [T102] `:jobs`, `:kill`, and quit/close safety with running jobs

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T102-jobs-kill-quit-safety
- **Parent Plan:** [project-info/plans/v2.0-concurrency-layouts.md] (Phase 11: Jobs & Split Layouts)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/command-language.md, project-info/specs/configuration.md; —
- **Depends on:** T101
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
`:jobs` lists the jobs in the Output tab. `:kill <id>` cancels a job and asks whether to remove a partial destination. Quitting with running jobs prompts (config `confirm_quit_with_jobs`).

## Acceptance Criteria
- [ ] Tests for kill mid-copy (partial dest kept or removed per the answer) and the quit prompt
- [ ] A killed job is journaled only for the completed ops

## Implementation Steps
- [ ] Commands
- [ ] Prompts
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
