# [T092] Bookmarks (`:bookmark`, `:jump`, `:bookmarks`)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T092-bookmarks
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 10: Developer & Cross-Platform Utilities)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/configuration.md; project-info/adr/0012-configuration-and-persistence.md
- **Depends on:** T065
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement the bookmark commands per configuration.md §3, persisted atomically in `bookmarks.toml`, with name validation, overwrite confirmation, delete, missing-path handling and palette completion (FR-5.2).

## Acceptance Criteria
- [ ] Tests for persistence round-trip, invalid names, missing target, cross-OS unresolved paths
- [ ] Bookmarks appear in the T075 palette
- [ ] Per-OS targets (configuration.md §3): a plain string or an OS-keyed table; `:bookmark` updates only the current OS key; a missing OS key gives an error (tests with an injected Platform)

## Implementation Steps
- [ ] Store module
- [ ] Commands
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
