# [T029] VirtualFs trait with LocalFs backend (FR-6.5 boundary for v2.5 remote)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T029-vfs-abstraction
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/opendal (reference only)
- **Local Specs & ADRs:** .project-info/specs/architecture.md, .project-info/specs/filesystem-platform.md; .project-info/adr/0015-vfs-abstraction-for-remote-fs.md, .project-info/adr/0016-remote-extension-scope-and-runtime.md, .project-info/adr/0002-cargo-workspace-crate-boundaries.md
- **Depends on:** T020, T022
- **Status:** Backlog

## Objective
Define the `VirtualFs` trait (BRD v2.1 FR-6.5; named `VirtualFs` in adr/0015, renamed by adr/0016), `VPath`, `VfsCaps`, `VMetadata`/`VDirEntry` and `VfsRegistry` in `clifexp-platform` (architecture.md §8), and implement `LocalFs` on top of std plus
the T021/T022 helpers. From here on, the loader, builtins and previews go only through `VirtualFs` (adr/0015). A `MemFs` test double is included for engine unit tests.

## Acceptance Criteria
- [ ] The trait and types are documented. `LocalFs` passes a shared conformance test suite that also runs against `MemFs`
- [ ] `bench_list_10k` via `LocalFs` is within 5% of the raw std baseline (no hot-path regression)
- [ ] Capabilities: `LocalFs` reports TRASH/HIDDEN_ATTR/SYMLINKS/PERMS/GIT/SEEK per OS. `MemFs` reports a minimal set, used to test the capability fallbacks
- [ ] A clippy `disallowed-methods` rule (or a CI grep) forbids `std::fs::*` in `clifexp-engine` and the loader modules
- [ ] No remote/network crate appears in `cargo tree` for the default build (FR-6.5)

## Implementation Steps
- [ ] Define the types and trait
- [ ] Implement LocalFs and MemFs
- [ ] Write the conformance suite
- [ ] Add the lint and bench comparison

## Session Notes & Progress Ledger
_No sessions yet._
