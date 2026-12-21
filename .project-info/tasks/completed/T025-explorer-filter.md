# [T025] Explorer live filter via `/` (nucleo-matcher)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase2-platform
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/nucleo-matcher
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md, .project-info/specs/command-language.md; —
- **Depends on:** T014, T024
- **Status:** Completed

## Objective
When `/` is pressed in the Explorer, each keystroke fuzzy-filters the current listing (nucleo-matcher, smart case) and highlights the
matched characters. Enter keeps the filter (shown in the status line), Esc clears it, and `cd` clears it.

## Acceptance Criteria
- [x] Filtering 10k entries per keystroke takes < 5 ms (bench)
- [x] Matched character indices are highlighted (snapshot)
- [x] The status segment `filter: <q>` is shown while a filter is active. Esc in the Explorer with an active filter clears it
- [x] The cursor stays on the same entry if it still matches, otherwise it goes to the first match

## Implementation Steps
- [x] Integrate `nucleo-matcher` (the matcher only, not the full `nucleo` threadpool)
- [x] Store the filtered index list in ExplorerState
- [x] Highlighting spans in the name column
- [x] Tests and bench

## Session Notes & Progress Ledger
### 2026-12-21 (Session 1)
- **Verified:** `cargo clippy --workspace --all-targets -- -D warnings` passed with 0 warnings/errors; user ran `cargo test --workspace` (snapshot `explorer_filtered_highlight_120x20` generated and verified) and `cargo bench -p clifexp --bench explorer -- bench_filter_10k_entries` (`655.50 µs` median, `[652.41 µs, 658.99 µs]`, well under the 5 ms budget).
- **Changes:**
  - Added `nucleo-matcher = "0.3.1"` in `Cargo.toml` and `crates/clifexp/Cargo.toml`
  - Created `crates/clifexp/src/state/filter.rs` with smart-case `nucleo-matcher` path matching and match-index extraction
  - Updated `crates/clifexp/src/state/types.rs` (`ExplorerState::filtered`, `visible_*` accessors, cursor preservation on filter/clear, reusable `Matcher`, `CachedRow::match_indices`)
  - Updated `crates/clifexp/src/state/keymap.rs` and `crates/clifexp/src/state/update.rs` (`Action::ClearFilter` on `Esc` in Explorer, live filter scroll-follow, clear filter on directory change, recompute on same-dir reload)
  - Updated `crates/clifexp/src/ui/mod.rs` and `crates/clifexp/src/ui/explorer.rs` (`Theme::explorer_match`, `(no matches)` state, highlighted match spans in the name column)
  - Added unit tests in `crates/clifexp/src/state/update.rs`, snapshot/highlight test in `crates/clifexp/src/ui/tests.rs`, and `bench_filter_10k_entries` in `crates/clifexp/benches/explorer.rs`
- **Next:** Task retired to `.project-info/tasks/completed/`; proceed to T026.
