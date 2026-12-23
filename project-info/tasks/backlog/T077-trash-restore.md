# [T077] Per-platform trash restore for undo

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T077-trash-restore
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 8: Fuzzy Palette & Undo)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/trash (os_limited::list, restore_all)
- **Local Specs & ADRs:** project-info/specs/filesystem-platform.md; project-info/adr/0007-delete-safety-trash-default.md, project-info/adr/0019-static-link-spike-results.md
- **Depends on:** T036
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `TrashBackend::restore(item)`: on Linux/Windows use the `trash::os_limited` list+restore keyed by original path and deletion time recorded in `FsOp::Trash`; on macOS move back from the
recorded trash location, or report not-undoable. Handle name collisions at the original location.

## Acceptance Criteria
- [ ] Real-trash tests on Linux and Windows CI (gated by an env var) and a macOS manual check
- [ ] Collision test: the original path is re-created after the trash → undo refuses with a message
- [ ] Re-check the `trash` maintenance decision of adr/0019 §4 before relying on `os_limited::restore_all` (5.4.2 is its final release)

## Implementation Steps
- [ ] Extend the TrashBackend
- [ ] Record the needed identifiers in T036's journal entries (migrate the struct)
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
