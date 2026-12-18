# ADR 0013: Testing strategy — pure update tests, FS tempdir tests, insta snapshots, CI on three OSes

- **Status:** Accepted
- **Date:** 2026-12-18

## Context
The cross-platform semantics (paths, hidden attributes, trash) and a keyboard-only UI have many edge cases. There is no
dedicated QA for terminal combinations.

## Decision
- The layers listed in specs/quality-and-nfr.md §3 are mandatory for each task that touches them. A task is not done until its tests exist and pass.
- `insta` snapshots of `TestBackend` buffers at a fixed 100×30 size plus one wide size (160×40). Graphics protocols are not snapshotted (only halfblocks).
- Platform-specific logic is written as pure functions taking an explicit `Platform` enum, so Windows path logic is tested on Linux CI too.
  Real-OS behavior (attributes, trash) is covered by `#[cfg(windows)]`/`#[cfg(target_os = "macos")]` tests run in the CI matrix.
- A manual terminal smoke checklist (specs/quality-and-nfr.md §2) is required before each release tag.

## Consequences
- CI time is about 3× a single-OS run. We cache with `Swatinem/rust-cache`.
- Changing snapshots requires a `cargo insta review` in the PR.
