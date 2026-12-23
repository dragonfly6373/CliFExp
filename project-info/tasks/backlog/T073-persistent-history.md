# [T073] Persistent command history

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T073-persistent-history
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 7: Selection, Variables & Chaining)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/configuration.md, project-info/specs/command-language.md; project-info/adr/0012-configuration-and-persistence.md
- **Depends on:** T065
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Persist the CLI history to `<data_dir>/history` (at most 1000, no consecutive duplicates, atomic writes on exit and every 20 commands) and load it at startup. Filter-mode queries are not stored.

## Acceptance Criteria
- [ ] Round-trip test across simulated restarts; a corrupted file is ignored with a warning
- [ ] Concurrent instances never corrupt the file (atomic rename test)

## Implementation Steps
- [ ] Implement the load/save
- [ ] Wire it into the CLI state
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
