# [T022] Entry metadata model and formatting

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T022-entry-metadata-model
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/chrono or docs.rs/jiff (local time formatting)
- **Local Specs & ADRs:** .project-info/specs/filesystem-platform.md, .project-info/specs/ui-layout-and-state.md; —
- **Depends on:** T021
- **Status:** Backlog

## Objective
Define `Entry { name, path, kind, size, mtime, perms, is_hidden, link_target, error }` and the formatters for permissions (Unix mode
and Windows synthesized), human size and date, per filesystem-platform.md §4 (FR-1.1).

## Acceptance Criteria
- [ ] Formatter tests: `drwxr-xr-x`, setuid/sticky bits, Windows synthesized perms with READONLY and PATHEXT, sizes 0/1023/1024/1.5K/10K/5.0G
- [ ] Broken symlink → kind `Link { broken: true }`, displayed red in the widget later
- [ ] Unreadable entry → `error` set, other fields `None` (test via a chmod 000 dir on Unix)
- [ ] Date formatting uses local time with the configurable format string

## Implementation Steps
- [ ] Choose the time crate (`jiff` preferred for tz correctness; record the choice in notes)
- [ ] Implement `Entry::from_dir_entry`
- [ ] Implement the formatters
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
