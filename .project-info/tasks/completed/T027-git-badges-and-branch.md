# [T027] Git status badges and branch label

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase2-platform
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/git2 (Repository::discover, statuses, StatusOptions)
- **Local Specs & ADRs:** .project-info/specs/git-integration.md; .project-info/adr/0011-static-binary-dependency-policy.md, .project-info/adr/0019-static-link-spike-results.md
- **Depends on:** T023, T024, T005
- **Status:** Completed

## Objective
Implement git-integration.md §1. On LoadDir, discover the repo, compute the `GitStatusMap` (cached per repo root, invalidated on reload
or mutation), aggregate badges for directories, and show the branch and dirty flag in the status line. Respect the soft timeout and large-repo guard.

## Acceptance Criteria
- [x] A fixture repo built in the test (git2 API: commit, then modify/stage/untracked/conflict) yields the expected badges for files and parent dirs
- [x] Detached HEAD shows `@<sha7>`. A non-repo dir shows no badge column content and no branch segment
- [x] Explorer listing never waits for git (the badges arrive in a later event; snapshot before/after)
- [x] A large-repo guard test with the threshold set low via a test hook
- [x] `git2 = 0.21` (`default-features = false`, `vendored-libgit2`) plus the `libz-sys` `static` pin per adr/0019 §1. The git2 0.21 API is used (`Reference::shorthand()` returns a `Result`)

## Implementation Steps
- [x] Implement `clifexp-platform::git` or a module in the binary (git2 types stay out of the engine)
- [x] Badge mapping and aggregation with priorities
- [x] Effect/AppEvent wiring and status segment
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-21 (Session 1)
- **Verified:** `cargo clippy --offline --workspace --all-targets -- -D warnings` passed cleanly; `cargo test --workspace` confirmed passing by user after fixing test height in `ui::tests::git_status_detached_head_large_repo_and_non_repo` to `12` (`MIN_HEIGHT`).
- **Static linkage note (adr/0011, adr/0019):** Added `git2 = { version = "0.21", default-features = false, features = ["vendored-libgit2"] }` and `libz-sys = { version = "1.1", default-features = false, features = ["libc", "stock-zlib", "static"] }` to workspace dependencies and `clifexp-platform`, keeping `git2` types out of `clifexp-engine` and out of public `clifexp-platform` APIs.
- **Changes:**
  - `Cargo.toml`, `crates/clifexp-platform/Cargo.toml`: added `git2` 0.21 and `libz-sys` static pin.
  - `crates/clifexp-platform/src/git.rs`, `crates/clifexp-platform/src/lib.rs`: implemented `GitBadge`, `GitStatusMap`, `GitRepoStatus`, `GitSkipReason`, `GitQueryOptions`, `GitStatusCache`, `discover_and_status`, `aggregate_directory_badges`, and fixture/unit tests.
  - `crates/clifexp/src/event.rs`, `crates/clifexp/src/main.rs`: added `Effect::LoadGitStatus`, `AppEvent::GitStatusLoaded`, `LoadGitStatusHandler` (gated by `VfsCaps::GIT`), per-repo cache invalidation on `:reload` / `RunCommand`, and async cancellation.
  - `crates/clifexp/src/state/types.rs`, `crates/clifexp/src/state/update.rs`: wired `ExplorerState` git fields, `RowCacheKey::git_gen`, non-blocking `DirLoaded` -> `LoadGitStatus` dispatch, stale-response filtering, and `:reload` force refresh.
  - `crates/clifexp/src/ui/mod.rs`, `crates/clifexp/src/ui/explorer.rs`, `crates/clifexp/src/ui/status.rs`, `crates/clifexp/src/ui/tests.rs`: styled badge column (`!`, `M`, `S`, `U`), status-bar branch/dirty/large-repo segments, and before/after render tests.
- **Next:** Activate T028 (File-type classification and open dispatch).
