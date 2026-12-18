# [T012] AppState, Focus/Overlay/TabSet types and pure update() skeleton

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T012-app-state-and-update
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/architecture.md, .project-info/specs/ui-layout-and-state.md; .project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T002
- **Status:** Backlog

## Objective
Define the core types from architecture.md §3 and the mode machine from ui-layout-and-state.md §2. Implement `update()` for
focus transitions (`:`, `/`, `Esc`, Enter), the quit confirm, resize and tick, with the ReqId stale-drop helper. No I/O.

## Acceptance Criteria
- [ ] Types compile in `clifexp/src/state/` with docs on every public item
- [ ] update() unit tests cover every transition arrow in ui-layout-and-state.md §2, plus quit-confirm (y/n/Esc)
- [ ] `ReqId` helper tests: a stale result is ignored and the latest is applied
- [ ] update() has no `std::fs`/`std::process` usage (enforced by a grep test or a clippy `disallowed_methods` config)

## Implementation Steps
- [ ] Write the types (`Focus`, `CliMode`, `Overlay`, `TabSet`, `ExplorerState` stub, `CliState`, `StatusLine`)
- [ ] Implement `update()` dispatch by event type, then by overlay → focus → view
- [ ] Add `clippy.toml` `disallowed-methods` scoped to the state module (or a test)
- [ ] Write table-driven transition tests

## Session Notes & Progress Ledger
_No sessions yet._
