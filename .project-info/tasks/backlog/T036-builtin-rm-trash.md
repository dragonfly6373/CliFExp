# [T036] rm with trash default, trash fallback, -f permanent and root guards

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T036-builtin-rm-trash
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/trash
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/filesystem-platform.md, .project-info/specs/configuration.md; .project-info/adr/0007-delete-safety-trash-default.md, .project-info/adr/0017-local-delete-semantics-trash-fallback.md, .project-info/adr/0019-static-link-spike-results.md
- **Depends on:** T035, T016, T005
- **Status:** Backlog

## Objective
Implement `rm` per adr/0017, which supersedes parts of adr/0007 (PO decision Q4):
- trash first (`delete_mode`); when the trash is unavailable, apply `trash_fallback` (`prompt` default with the exact text `Trash unavailable on this filesystem. Permanently delete <file>? [y/N]`, `permanent`, `error`);
- **`-f` bypasses the trash and permanently deletes with no prompt**;
- `--permanent` without `-f` confirms recursive deletes, and `--trash` forces the trash;
- root/home/drive-root/cwd-ancestor guards apply even with `-f`.
Journals `Trash`/`DeletePermanent`.

## Acceptance Criteria
- [ ] Tempdir tests: trash a file and a dir (the item appears in the OS trash on CI-supported OSes, or behind a feature-gated real-trash test), permanent delete of a file, a dir without -r errors
- [ ] `rm -f` and `rm -rf` delete permanently without asking (the scripted Prompter asserts it was **not** asked) and never call the trash backend
- [ ] `trash_fallback` = prompt/permanent/error each behave per adr/0017 with a failing fake trash backend. `N`/Esc keeps the file
- [ ] `rm --trash -f` uses the trash. `rm -r --permanent dir` (no -f) prompts
- [ ] Guard tests for `/`, `~`, `C:\` and the cwd's parent
- [ ] Guards still refuse with `-f` (`rm -rf ~` errors)
- [ ] `trash` is pinned `=5.4.2` and used only behind `TrashBackend` (adr/0019 §4). At activation, re-check RUSTSEC and upstream status; if a fork or own backends are needed, record the choice in a new ADR

## Implementation Steps
- [ ] Add `trash_fallback` handling against T016 config
- [ ] Implement `TrashBackend` trait (real: `trash` crate; test: fake)
- [ ] Implement rm
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
