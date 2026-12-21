# [T012] AppState, Focus/Overlay/TabSet types and pure update() skeleton

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase1-foundation
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/architecture.md, .project-info/specs/ui-layout-and-state.md; .project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T002
- **Status:** Completed

## Objective
Define the core types from architecture.md §3 and the mode machine from ui-layout-and-state.md §2. Implement `update()` for
focus transitions (`:`, `/`, `Esc`, Enter), the quit confirm, resize and tick, with the ReqId stale-drop helper. No I/O.

## Acceptance Criteria
- [x] Types compile in `clifexp/src/state/` with docs on every public item
- [x] update() unit tests cover every transition arrow in ui-layout-and-state.md §2, plus quit-confirm (y/n/Esc)
- [x] `ReqId` helper tests: a stale result is ignored and the latest is applied
- [x] update() has no `std::fs`/`std::process` usage (enforced by a grep test or a clippy `disallowed_methods` config)

## Implementation Steps
- [x] Write the types (`Focus`, `CliMode`, `Overlay`, `TabSet`, `ExplorerState` stub, `CliState`, `StatusLine`)
- [x] Implement `update()` dispatch by event type, then by overlay → focus → view
- [x] Add `clippy.toml` `disallowed-methods` scoped to the state module (or a test)
- [x] Write table-driven transition tests

## Session Notes & Progress Ledger
### 2026-12-21 (Session 1)
- **Verified:** `cargo fmt -p clifexp -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` (with `#![deny(missing_docs)]` on `state`) passed with 0 warnings. `cargo test --workspace` verified passing by user.
- **KB Consulted:** `.project-info/specs/architecture.md`, `.project-info/specs/ui-layout-and-state.md`, `.project-info/adr/0004-state-machine-update-effects.md`.
- **Changes:** Merged `task/T011-event-loop-and-workers` into `dev/phase1-foundation`. Created `crates/clifexp/src/state/{mod,req,types,update}.rs`, removed unused `crates/clifexp/src/app.rs`, added `DirLoaded`/`ImageDecoded` variants to `AppEvent` and `DecodeImage` to `Effect` in `crates/clifexp/src/event.rs`, and wired `AppState` + `state::update` into `crates/clifexp/src/main.rs`.
- **Next:** Retired to `.project-info/tasks/completed/` and activated T013.
