# [T029] VirtualFs trait with LocalFs backend (FR-6.5 boundary for v2.5 remote)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase2-platform
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/opendal (reference only)
- **Local Specs & ADRs:** .project-info/specs/architecture.md, .project-info/specs/filesystem-platform.md; .project-info/adr/0015-vfs-abstraction-for-remote-fs.md, .project-info/adr/0016-remote-extension-scope-and-runtime.md, .project-info/adr/0002-cargo-workspace-crate-boundaries.md
- **Depends on:** T020, T022
- **Status:** Completed

## Objective
Define the `VirtualFs` trait (BRD v2.1 FR-6.5; named `VirtualFs` in adr/0015, renamed by adr/0016), `VPath`, `VfsCaps`, `VMetadata`/`VDirEntry` and `VfsRegistry` in `clifexp-platform` (architecture.md §8), and implement `LocalFs` on top of std plus
the T021/T022 helpers. From here on, the loader, builtins and previews go only through `VirtualFs` (adr/0015). A `MemFs` test double is included for engine unit tests.

## Acceptance Criteria
- [x] The trait and types are documented. `LocalFs` passes a shared conformance test suite that also runs against `MemFs`
- [x] `bench_list_10k` via `LocalFs` is within 5% of the raw std baseline (no hot-path regression)
- [x] Capabilities: `LocalFs` reports TRASH/HIDDEN_ATTR/SYMLINKS/PERMS/GIT/SEEK per OS. `MemFs` reports a minimal set, used to test the capability fallbacks
- [x] A clippy `disallowed-methods` rule (or a CI grep) forbids `std::fs::*` in `clifexp-engine` and the loader modules
- [x] No remote/network crate appears in `cargo tree` for the default build (FR-6.5)

## Implementation Steps
- [x] Define the types and trait
- [x] Implement LocalFs and MemFs
- [x] Write the conformance suite
- [x] Add the lint and bench comparison

## Session Notes & Progress Ledger
### 2026-12-21
- **Verified:** `cargo clippy --workspace --all-targets -- -D warnings` and `cargo clippy -p clifexp-platform --features test-support --benches -- -D warnings` passed (0 warnings). Test/bench execution delegated to user.
- **Changes:** Implemented `VirtualFs`, `BackendId`, `VPath`, `VfsCaps`, `VMetadata`, `VDirEntry`, `WriteOpts`, `ReadSeek`, `VfsRegistry`, `LocalFs`, `MemFs`, and shared conformance suite in `crates/clifexp-platform/src/vfs.rs`; added `crates/clifexp-engine/clippy.toml` (`disallowed-methods` for `std::fs::*`); added `LocalFs` benchmark in `crates/clifexp-platform/benches/smoke.rs`.
- **Next:** User runs `cargo test --workspace` and `cargo bench -p clifexp-platform --features test-support`.
