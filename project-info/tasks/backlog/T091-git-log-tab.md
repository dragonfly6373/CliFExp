# [T091] `:git log` tab

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T091-git-log-tab
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 10: Developer & Cross-Platform Utilities)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/git2 (Revwalk)
- **Local Specs & ADRs:** project-info/specs/git-integration.md; —
- **Depends on:** T090
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Render `:git log [-n N] [path]` (at most 500 by default) as `sha · date · author · subject` rows. `Enter` opens that commit's diff in a new tab.

## Acceptance Criteria
- [ ] Golden snapshot on the fixture repo; path-filtered log test
- [ ] A 100k-commit repo shows the first page quickly (lazy revwalk) — manual check on a large public repo clone

## Implementation Steps
- [ ] Revwalk with path filtering
- [ ] Commit diff tab
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
