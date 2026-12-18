# [T025] Explorer live filter via `/` (nucleo-matcher)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T025-explorer-filter
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/nucleo-matcher
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md, .project-info/specs/command-language.md; —
- **Depends on:** T014, T024
- **Status:** Backlog

## Objective
When `/` is pressed in the Explorer, each keystroke fuzzy-filters the current listing (nucleo-matcher, smart case) and highlights the
matched characters. Enter keeps the filter (shown in the status line), Esc clears it, and `cd` clears it.

## Acceptance Criteria
- [ ] Filtering 10k entries per keystroke takes < 5 ms (bench)
- [ ] Matched character indices are highlighted (snapshot)
- [ ] The status segment `filter: <q>` is shown while a filter is active. Esc in the Explorer with an active filter clears it
- [ ] The cursor stays on the same entry if it still matches, otherwise it goes to the first match

## Implementation Steps
- [ ] Integrate `nucleo-matcher` (the matcher only, not the full `nucleo` threadpool)
- [ ] Store the filtered index list in ExplorerState
- [ ] Highlighting spans in the name column
- [ ] Tests and bench

## Session Notes & Progress Ledger
_No sessions yet._
