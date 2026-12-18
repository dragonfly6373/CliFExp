# [T021] Hidden-file detection and Windows HIDDEN attribute on create

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T021-hidden-files
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/windows-sys (SetFileAttributesW), doc.rust-lang.org/std/os/windows/fs/trait.MetadataExt.html
- **Local Specs & ADRs:** .project-info/specs/filesystem-platform.md; .project-info/adr/0002-cargo-workspace-crate-boundaries.md
- **Depends on:** T020
- **Status:** Backlog

## Objective
Implement `is_hidden(name, metadata)` (dotfile, macOS UF_HIDDEN, Windows FILE_ATTRIBUTE_HIDDEN) and `apply_hidden_on_create(path)`,
which sets the HIDDEN attribute for dot-named files and directories on Windows (FR-2.2). This is the only `unsafe` code, isolated in `platform::windows`.

## Acceptance Criteria
- [ ] The pure name rule is tested on all OSes. Attribute reading/setting tests are `#[cfg(windows)]` and pass in Windows CI
- [ ] The macOS `UF_HIDDEN` check is tested on the macOS CI with `chflags hidden`
- [ ] `apply_hidden_on_create` is a no-op on Unix (test)
- [ ] The `unsafe` block has a `// SAFETY:` comment, and `unsafe_code` is allowed only in that module

## Implementation Steps
- [ ] Implement the cross-platform API plus `#[cfg]` shims
- [ ] Windows: `SetFileAttributesW` via `windows-sys` with a wide string
- [ ] Tests per OS

## Session Notes & Progress Ledger
_No sessions yet._
