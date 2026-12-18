# [T017] Tab manager: open/dedup/close/switch, Output tab

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T017-tab-manager
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md; .project-info/adr/0004-state-machine-update-effects.md, .project-info/adr/0006-command-output-routing.md
- **Depends on:** T013, T015
- **Status:** Backlog

## Objective
Implement the `TabSet` behavior per ui-layout-and-state.md §4: open (dedup by canonical path), close (focus the left neighbor), next/prev wraparound, jump by number,
`Alt+1..9` (9 = last), per-tab view state, the loading marker ` *`, and the special reusable Output tab (created on demand by T033; plain-text view until T051).

## Acceptance Criteria
- [ ] update() tests for dedup, closing the active/non-active/last tab, wraparound, `Alt+9`
- [ ] Tab bar snapshot with the loading marker and the Output tab
- [ ] Switching tabs never re-triggers a render effect (test asserts no Effect emitted)

## Implementation Steps
- [ ] Implement TabSet with `TabId` (stable ids rather than indices)
- [ ] Migrate the Output tab handling
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
