# [T090] `:git diff` tab

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T090-git-diff-tab
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 10: Developer & Cross-Platform Utilities)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/git2 (Diff, Patch)
- **Local Specs & ADRs:** project-info/specs/git-integration.md; project-info/adr/0009-document-render-pipeline-styleddoc.md, project-info/adr/0011-static-binary-dependency-policy.md
- **Depends on:** T027, T065
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Render `:git diff [--staged] [path]` as a StyledDoc tab with colored hunks and a line-number gutter. `Enter` on a hunk opens the file at that line (reusing T058) (FR-5.1).

## Acceptance Criteria
- [ ] Golden snapshots against a fixture repo with add/modify/delete/rename/binary changes
- [ ] No-changes → message instead of an empty tab

## Implementation Steps
- [ ] Diff → StyledDoc converter
- [ ] Command wiring
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
