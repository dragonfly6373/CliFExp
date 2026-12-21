# [T017] Tab manager: open/dedup/close/switch, Output tab

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase1-foundation
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md; .project-info/adr/0004-state-machine-update-effects.md, .project-info/adr/0006-command-output-routing.md
- **Depends on:** T013, T015
- **Status:** Completed

## Objective
Implement the `TabSet` behavior per ui-layout-and-state.md §4: open (dedup by canonical path), close (focus the left neighbor), next/prev wraparound, jump by number,
`Alt+1..9` (9 = last), per-tab view state, the loading marker ` *`, and the special reusable Output tab (created on demand by T033; plain-text view until T051).

## Acceptance Criteria
- [x] update() tests for dedup, closing the active/non-active/last tab, wraparound, `Alt+9`
- [x] Tab bar snapshot with the loading marker and the Output tab
- [x] Switching tabs never re-triggers a render effect (test asserts no Effect emitted)

## Implementation Steps
- [x] Implement TabSet with `TabId` (stable ids rather than indices)
- [x] Migrate the Output tab handling
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-21 (Session 1)
- **Verified:** `cargo fmt -p clifexp -- --check`, `cargo check --workspace --all-targets`, `cargo clippy --workspace --all-targets -- -D warnings` all exited 0; `cargo test -p clifexp` verified passing by user.
- **KB Consulted:** Local specs `.project-info/specs/ui-layout-and-state.md` (§4, §5), `.project-info/adr/0004-state-machine-update-effects.md`, `.project-info/adr/0006-command-output-routing.md`.
- **Changes:**
  - `crates/clifexp/src/event.rs`: Added `AppEvent::{OpenTab, DocLoaded, CloseTab, ShowOutput}` and `Effect::RenderDoc`.
  - `crates/clifexp/src/state/types.rs` & `mod.rs`: Added `canonical_path` and `search` to `DocTabState`; added `OutputTabState` and `TabKind::Output`; expanded `TabSet` with `TabId`-based lookup/select/close (`get`, `get_mut`, `index_of`, `active_id`, `close_by_id`, `close_index`, `select_by_id`, `select_number`, `select_shortcut`, `open_doc_canonical`, `open_or_replace_output`, `output_tab_id`, `set_loading`).
  - `crates/clifexp/src/state/update.rs`: Wired tab open/dedup/close/loading/output events, `:q` closing active doc/output tab vs quitting on Explorer, `:tabclose [n]`, `:tab <n>`, `Alt+1..9` (`Alt+9` = last), Output tab scrolling, and added `update()` unit tests.
  - `crates/clifexp/src/main.rs`: Handled `Effect::RenderDoc` in event loop dispatch.
  - `crates/clifexp/src/ui/{tabbar.rs,status.rs,mod.rs,tests.rs}` & `crates/clifexp/src/ui/snapshots/clifexp__ui__tests__tabbar_loading_and_output_100x30.snap`: Rendered Output tab in tab bar (with ` *` loading support), status line, and plain-text viewport; added tab bar loading + Output snapshot test.
- **Next:** Task completed and retired; Phase 1 Foundation is complete. Proceed to Phase 2 (`T023`) or Phase 3 (`T030`).
