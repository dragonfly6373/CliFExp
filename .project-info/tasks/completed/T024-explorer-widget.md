# [T024] Explorer list widget: virtualized rows, columns, navigation

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase2-platform
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/ratatui/widgets/Table
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md; .project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T013, T015, T023
- **Status:** Completed

## Objective
Render the explorer per ui-layout-and-state.md §3: badge/name/size/mtime/perms columns with responsive dropping, symlink display,
hidden toggle, and only the visible rows formatted. Implement the navigation keys (j/k, gg/G, Ctrl+D/U, PgUp/PgDn, l/Enter, h/Backspace, `~`, `.`, r/F5).

## Acceptance Criteria
- [x] Snapshots: a normal dir; narrow widths 60/80/120 dropping columns; symlinks and broken links; empty dir (`(empty)`); error entries
- [x] `bench_render_explorer` for 10k entries at 200×60 is < 4 ms
- [x] update() tests for every navigation key, including clamping and scroll-follow behavior
- [x] Entering a file calls the open-dispatch stub (completed in T028)

## Implementation Steps
- [x] Implement the row formatting cache keyed by (width, sort, filter generation)
- [x] Implement the widget using `Table` with a manual offset
- [x] Implement the navigation in update()
- [x] Snapshots and bench

## Session Notes & Progress Ledger
### 2026-12-21 (Session 1)
- **Verified:**
  - `cargo clippy --workspace --all-targets -- -D warnings`: passed (exit 0).
  - `cargo test --workspace`: all 122 tests passed (77 `clifexp` lib, 6 `clifexp` bin, 3 `cli` integration, 36 `clifexp-platform`), including all new Explorer snapshots and navigation tests.
  - `cargo bench -p clifexp --bench explorer`: `bench_render_explorer` (10k entries at 200×60) measured `[535.32 µs 551.68 µs 568.44 µs]` (~0.55 ms, well under the `< 4 ms` budget).
- **KB Consulted:** Local specs `.project-info/specs/ui-layout-and-state.md` (§3, §6, §7) and `.project-info/adr/0004-state-machine-update-effects.md`.
- **Changes:**
  - `crates/clifexp/src/state/types.rs`, `crates/clifexp/src/state/mod.rs`, `crates/clifexp/src/state/req.rs`: added `RowCacheKey`, `CachedRow`, `RowFormatCache`, `filter_gen`/`entries_gen`, and `ExplorerState` cursor/scroll-follow helpers.
  - `crates/clifexp/src/state/update.rs`: implemented explorer navigation (`j`/`k`, `Down`/`Up`, `gg`/`Home`, `G`/`End`, `Ctrl+D`/`Ctrl+U`, `PgDn`/`PgUp`, `l`/`Right`/`Enter`, `h`/`Left`/`Backspace`, `~`, `.`, `r`/`F5`), scroll-follow on move/load/resize, open-dispatch stub for non-directory entries, and unit tests.
  - `crates/clifexp/src/ui/explorer.rs`, `crates/clifexp/src/ui/mod.rs`: implemented virtualized Explorer `Table` widget with manual offset, sparse row formatting cache, responsive column dropping (`perms` < 100, `mtime` < 75, `size` < 55), symlink/broken-link/error/`(empty)` rendering, and 16-color/`NO_COLOR` theme styles.
  - `crates/clifexp/src/lib.rs`, `crates/clifexp/src/main.rs`, `crates/clifexp/Cargo.toml`, `crates/clifexp/benches/explorer.rs`: exposed library target, initialized `viewport_size` from terminal size, and added `bench_render_explorer` (10k entries at 200×60).
  - `crates/clifexp/src/ui/tests.rs`: added snapshot tests (normal dir, narrow widths 80/60/45, symlinks & broken links, empty dir, error entries) and row-cache virtualization/invalidation test.
- **Next:** Awaiting user approval to commit changes, retire `T024` to `.project-info/tasks/completed/`, mark `T024` done in `v1.0-mvp.md`, and activate `T025`.
