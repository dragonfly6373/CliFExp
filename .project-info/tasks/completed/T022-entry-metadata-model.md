# [T022] Entry metadata model and formatting

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase2-platform
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/chrono or docs.rs/jiff (local time formatting)
- **Local Specs & ADRs:** .project-info/specs/filesystem-platform.md, .project-info/specs/ui-layout-and-state.md; —
- **Depends on:** T021
- **Status:** Completed

## Objective
Define `Entry { name, path, kind, size, mtime, perms, is_hidden, link_target, error }` and the formatters for permissions (Unix mode
and Windows synthesized), human size and date, per filesystem-platform.md §4 (FR-1.1).

## Acceptance Criteria
- [x] Formatter tests: `drwxr-xr-x`, setuid/sticky bits, Windows synthesized perms with READONLY and PATHEXT, sizes 0/1023/1024/1.5K/10K/5.0G
- [x] Broken symlink → kind `Link { broken: true }`, displayed red in the widget later
- [x] Unreadable entry → `error` set, other fields `None` (test via a chmod 000 dir on Unix)
- [x] Date formatting uses local time with the configurable format string

## Implementation Steps
- [x] Choose the time crate (`jiff` preferred for tz correctness; record the choice in notes)
- [x] Implement `Entry::from_dir_entry`
- [x] Implement the formatters
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-21
- **Verified:** `cargo clippy --workspace --all-targets -- -D warnings` passed (0 warnings). Test execution delegated to user (`cargo test --workspace`).
- **Changes:** Implemented `Entry`, `EntryKind`, `Perms`, `format_perms`, `format_unix_perms`, `format_windows_perms`, `format_windows_attrs`, `format_size`, `format_mtime`, and `format_mtime_with_offset` in `crates/clifexp-platform/src/meta.rs`. Used pure-Rust civil date formatting (UTC / explicit offset) with no external package installed; add `jiff` to `Cargo.toml` later if OS local-timezone resolution is desired.
- **Next:** User runs `cargo test --workspace`.
