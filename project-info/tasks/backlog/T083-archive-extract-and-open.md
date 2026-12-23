# [T083] `:extract` and opening archive entries in tabs

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T083-archive-extract-and-open
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 9: Media & Data Tools)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/command-language.md; —
- **Depends on:** T082, T039
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
`:extract [dest]` (default `./<stem>/`) runs as a command job reusing the T039 slip guards, journaled. `Enter` on a text entry (≤ 5 MB) streams it into a read-only doc tab titled
`archive:inner/path`, rendered by the matching renderer.

## Acceptance Criteria
- [ ] Integration tests for extract into the default and a custom dest, plus the malicious fixtures
- [ ] Opening a `.md` inside a zip renders Markdown

## Implementation Steps
- [ ] Command plus modal action
- [ ] Virtual-path doc source
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
