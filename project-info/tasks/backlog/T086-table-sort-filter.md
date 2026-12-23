# [T086] Table `:sort` and `/` row filter

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T086-table-sort-filter
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 9: Media & Data Tools)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/command-language.md; —
- **Depends on:** T084
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `:sort <col|index> [desc]` (type-aware stable sort: numeric, ISO date, natural string) and `/query` row filtering (substring across cells, `col:value` scoping), with status `rows m/n`.

## Acceptance Criteria
- [ ] Tests for mixed-type columns, stability, and `col:value` against an unknown column (error)
- [ ] Sorting 1 million rows takes < 1 s on a worker with the UI responsive

## Implementation Steps
- [ ] Sort key inference
- [ ] Filter index
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
