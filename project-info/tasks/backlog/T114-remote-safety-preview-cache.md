# [T114] Remote safety rules and streaming preview cache

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T114-remote-safety-preview-cache
- **Parent Plan:** [project-info/plans/v2.5-remote-extension.md] (Phase 12: Remote Extension)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/filesystem-platform.md, project-info/specs/architecture.md, project-info/specs/command-language.md, project-info/specs/previews-and-renderers.md; project-info/adr/0015-vfs-abstraction-for-remote-fs.md, project-info/adr/0016-remote-extension-scope-and-runtime.md, project-info/adr/0007-delete-safety-trash-default.md
- **Depends on:** T111, T076
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement FR-6.3/6.4:
- remote `rm` always confirms (even with `-f`);
- remote ops are journaled `undoable = false`, and `:undo` reports `cannot undo remote operation`;
- read-only previews stream remote files into the LRU temp cache (`remote.cache_max_bytes`, purged on exit) before the image modal or a doc tab opens them;
- finalize which builtins are supported per backend (with clear errors for the rest).

## Acceptance Criteria
- [ ] Tests with a MemFs-backed fake remote: `rm -rf` prompts; `:undo` is refused and the local undo stack is untouched
- [ ] Opening a remote PDF/image goes through the cache with a progress spinner. Cache eviction and exit purge are tested
- [ ] The supported-builtin matrix is documented in filesystem-platform.md §10 and tested

## Implementation Steps
- [ ] Safety hooks in rm and the journal
- [ ] Preview cache
- [ ] Builtin capability matrix
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
