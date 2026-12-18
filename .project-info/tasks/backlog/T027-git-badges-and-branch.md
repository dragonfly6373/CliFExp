# [T027] Git status badges and branch label

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T027-git-badges-and-branch
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/git2 (Repository::discover, statuses, StatusOptions)
- **Local Specs & ADRs:** .project-info/specs/git-integration.md; .project-info/adr/0011-static-binary-dependency-policy.md, .project-info/adr/0019-static-link-spike-results.md
- **Depends on:** T023, T024, T005
- **Status:** Backlog

## Objective
Implement git-integration.md §1. On LoadDir, discover the repo, compute the `GitStatusMap` (cached per repo root, invalidated on reload
or mutation), aggregate badges for directories, and show the branch and dirty flag in the status line. Respect the soft timeout and large-repo guard.

## Acceptance Criteria
- [ ] A fixture repo built in the test (git2 API: commit, then modify/stage/untracked/conflict) yields the expected badges for files and parent dirs
- [ ] Detached HEAD shows `@<sha7>`. A non-repo dir shows no badge column content and no branch segment
- [ ] Explorer listing never waits for git (the badges arrive in a later event; snapshot before/after)
- [ ] A large-repo guard test with the threshold set low via a test hook
- [ ] `git2 = 0.21` (`default-features = false`, `vendored-libgit2`) plus the `libz-sys` `static` pin per adr/0019 §1. The git2 0.21 API is used (`Reference::shorthand()` returns a `Result`)

## Implementation Steps
- [ ] Implement `clifexp-platform::git` or a module in the binary (git2 types stay out of the engine)
- [ ] Badge mapping and aggregation with priorities
- [ ] Effect/AppEvent wiring and status segment
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
