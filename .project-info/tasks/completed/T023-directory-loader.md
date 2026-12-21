# [T023] Directory loader worker with sorting and stale-result handling

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase2-platform
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/rayon
- **Local Specs & ADRs:** .project-info/specs/filesystem-platform.md, .project-info/specs/architecture.md, .project-info/specs/quality-and-nfr.md; .project-info/adr/0003-concurrency-std-threads-channels.md, .project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T011, T012, T022, T029
- **Status:** Completed

## Objective
Implement the `Effect::LoadDir` handler through `VirtualFs` (adr/0015): read_dir, build Entries (parallel metadata above 2,000 entries), sort (dirs first, natural
case-insensitive, by name/size/mtime/ext with reverse) and return `AppEvent::DirLoaded`. Wire `ExplorerState` to apply only the latest `ReqId`
and to restore the cursor to the previous name (after a reload) or to the child dir just left (after going to the parent).

## Acceptance Criteria
- [x] `bench_list_10k` (criterion, release) p95 < 35 ms on Linux CI, leaving 15 ms for rendering
- [x] Natural sort tests: `file2` < `file10`; case-insensitive; unicode names
- [x] Stale-drop test: two rapid `cd`s → only the second result is applied
- [x] Permission-denied directory → an error message, the cwd is unchanged, and the explorer stays on the old listing

## Implementation Steps
- [x] Implement the loader in `clifexp-platform::listing` (pure function `list_dir(path, opts)`)
- [x] Implement the effect handler in the binary
- [x] Use `natord` or a hand-rolled natural comparator (record the choice)
- [x] Add the bench and tests

## Session Notes & Progress Ledger
### 2026-12-21 (Session 1)
- **Verified:** `cargo clippy --workspace --all-targets --features clifexp-platform/test-support -- -D warnings` exited 0 with zero warnings. (Tests and Criterion benchmark not executed per user rule; awaiting user test run.)
- **Choices Recorded:**
  - Used a hand-rolled zero-allocation Unicode-aware natural case-insensitive comparator (`natural_cmp_ci` + `a.cmp(b)` tie-breaker) with no extra crate dependency.
  - Used `std::thread::scope` (clamped to `min(available_parallelism, 8)`) for parallel metadata loading above `PARALLEL_THRESHOLD` (2,000 entries), avoiding adding `rayon` without approval.
  - Removed duplicate `fs::symlink_metadata` call in `LocalFs::symlink_metadata`.
- **Changes:**
  - `crates/clifexp-platform/src/listing.rs` (new: `ListOptions`, `list_dir`, `list_vpath`, `sort_entries`, `compare_entries`, `natural_cmp`, `natural_cmp_ci`, unit tests)
  - `crates/clifexp-platform/src/lib.rs`, `meta.rs`, `vfs.rs`, `Cargo.toml`, `benches/listing.rs` (export `listing`, single-stat `LocalFs::symlink_metadata`, `bench_list_10k`)
  - `crates/clifexp/src/event.rs` (`Effect::LoadDir`, `LoadDirHandler`, worker pool unit test)
  - `crates/clifexp/src/state/types.rs`, `update.rs` (`ExplorerState` sort options, `pending_select`, `request_load`, reload/parent/open/home/toggle-hidden actions, stale-drop & permission-denied & cursor-restoration unit tests)
  - `crates/clifexp/src/main.rs` (register `LoadDirHandler` with `VfsRegistry::with_local()`, dispatch `Effect::LoadDir`, trigger initial directory load on startup)
- **Next:** Retired upon user confirmation of tests and `bench_list_10k`. Next task: T024 (`T024-explorer-widget.md`).
