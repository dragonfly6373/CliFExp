# [T013] Base layout render: tab bar, viewport, status line, CLI line

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase1-foundation
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/ratatui/layout, docs.rs/ratatui/widgets/Tabs
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md; .project-info/adr/0004-state-machine-update-effects.md, .project-info/adr/0013-testing-strategy.md
- **Depends on:** T012, T004
- **Status:** Completed

## Objective
Implement `draw(&AppState, &mut Frame)` for the four layout regions, the tab bar formatting/overflow rules, the status line
segment renderer (message override + levels) and the "Terminal too small" screen, all per ui-layout-and-state.md §1 and §5.

## Acceptance Criteria
- [x] insta snapshots at 100×30 and 160×40 for: Explorer-only tabs, 5 tabs with overflow, error message, CLI focused (`: ` prompt with cursor), too-small (39×11)
- [x] Messages expire after 4 s via Tick (unit test with injected clock)
- [x] NO_COLOR env produces a style-free snapshot variant

## Implementation Steps
- [x] Implement `ui/layout.rs`, `ui/tabbar.rs`, `ui/status.rs`, `ui/cli.rs`
- [x] Inject a `Clock` trait into the state for testable expiry
- [x] Write the snapshots

## Session Notes & Progress Ledger
### 2026-12-21 (Session 1)
- **Verified:** `cargo fmt -p clifexp -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` passed cleanly. Test execution is prohibited for the agent; user needs to run `INSTA_UPDATE=always cargo test -p clifexp` (or `cargo insta test --review`) to generate/review the `insta` snapshots and run the unit tests.
- **KB Consulted:** `.project-info/specs/ui-layout-and-state.md` (§1, §5, §7), `.project-info/adr/0004-state-machine-update-effects.md`, `.project-info/adr/0013-testing-strategy.md`.
- **Changes:**
  - Added `crates/clifexp/src/state/clock.rs` (`Clock`, `SystemClock`, `FakeClock`) and injected `Arc<dyn Clock>` into `AppState`; switched `StatusMessage` expiry to `expires_at: Option<Instant>` (`INFO_MESSAGE_TTL = 4s`) checked in `handle_tick`.
  - Replaced `crates/clifexp/src/ui.rs` with `crates/clifexp/src/ui/{mod,layout,tabbar,status,cli,tests}.rs` implementing `draw(&AppState, &mut Frame)`, 4-region layout, `<40×12` too-small screen, tab bar with `[active]`, ` *` loading indicator and `‹ ›` overflow markers, status line context segments & message override levels, CLI prompt with cursor positioning, `NO_COLOR` style-free theme, and `insta` snapshot tests.
  - Wired `ui::draw`, `NO_COLOR`, and `home_dir` into `crates/clifexp/src/main.rs`.
- **Next:** User verified tests and 11 generated `insta` snapshots; snapshots committed on `dev/phase1-foundation`, T013 retired to `.project-info/tasks/completed/`, and T014 activated.
