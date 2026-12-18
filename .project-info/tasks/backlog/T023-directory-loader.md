# [T023] Directory loader worker with sorting and stale-result handling

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T023-directory-loader
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/rayon
- **Local Specs & ADRs:** .project-info/specs/filesystem-platform.md, .project-info/specs/architecture.md, .project-info/specs/quality-and-nfr.md; .project-info/adr/0003-concurrency-std-threads-channels.md, .project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T011, T012, T022, T029
- **Status:** Backlog

## Objective
Implement the `Effect::LoadDir` handler through `VirtualFs` (adr/0015): read_dir, build Entries (parallel metadata above 2,000 entries), sort (dirs first, natural
case-insensitive, by name/size/mtime/ext with reverse) and return `AppEvent::DirLoaded`. Wire `ExplorerState` to apply only the latest `ReqId`
and to restore the cursor to the previous name (after a reload) or to the child dir just left (after going to the parent).

## Acceptance Criteria
- [ ] `bench_list_10k` (criterion, release) p95 < 35 ms on Linux CI, leaving 15 ms for rendering
- [ ] Natural sort tests: `file2` < `file10`; case-insensitive; unicode names
- [ ] Stale-drop test: two rapid `cd`s → only the second result is applied
- [ ] Permission-denied directory → an error message, the cwd is unchanged, and the explorer stays on the old listing

## Implementation Steps
- [ ] Implement the loader in `clifexp-platform::listing` (pure function `list_dir(path, opts)`)
- [ ] Implement the effect handler in the binary
- [ ] Use `natord` or a hand-rolled natural comparator (record the choice)
- [ ] Add the bench and tests

## Session Notes & Progress Ledger
_No sessions yet._
