# [T085] JSON table and tree viewer

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T085-table-viewer-json
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 9: Media & Data Tools)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/serde_json
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md; —
- **Depends on:** T084
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
A JSON array of objects → TableDoc (columns = union of keys, ordered by the first 1,000 rows). Any other JSON → a collapsible tree view (expand/collapse, path shown in the status line). Invalid JSON falls back to the code view with the error position.

## Acceptance Criteria
- [ ] Fixture snapshots for array-of-objects, nested objects and scalars
- [ ] A 100 MB JSON file loads on a worker without freezing the UI

## Implementation Steps
- [ ] Shape detection
- [ ] Tree widget
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
