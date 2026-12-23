# [T036] rm with trash default, trash fallback, -f permanent and root guards

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/trash
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/filesystem-platform.md, .project-info/specs/configuration.md; .project-info/adr/0007-delete-safety-trash-default.md, .project-info/adr/0017-local-delete-semantics-trash-fallback.md, .project-info/adr/0019-static-link-spike-results.md
- **Depends on:** T035, T016, T005
- **Status:** Completed (user asked to run all of Phase 3, 2026-12-23)

## Objective
Implement `rm` per adr/0017, which supersedes parts of adr/0007 (PO decision Q4):
- trash first (`delete_mode`); when the trash is unavailable, apply `trash_fallback` (`prompt` default with the exact text `Trash unavailable on this filesystem. Permanently delete <file>? [y/N]`, `permanent`, `error`);
- **`-f` bypasses the trash and permanently deletes with no prompt**;
- `--permanent` without `-f` confirms recursive deletes, and `--trash` forces the trash;
- root/home/drive-root/cwd-ancestor guards apply even with `-f`.
Journals `Trash`/`DeletePermanent`.

## Acceptance Criteria
- [x] Tempdir tests: trash a file and a dir (the item appears in the OS trash on CI-supported OSes, or behind a feature-gated real-trash test), permanent delete of a file, a dir without -r errors
- [x] `rm -f` and `rm -rf` delete permanently without asking (the scripted Prompter asserts it was **not** asked) and never call the trash backend
- [x] `trash_fallback` = prompt/permanent/error each behave per adr/0017 with a failing fake trash backend. `N`/Esc keeps the file
- [x] `rm --trash -f` uses the trash. `rm -r --permanent dir` (no -f) prompts
- [x] Guard tests for `/`, `~`, `C:\` and the cwd's parent
- [x] Guards still refuse with `-f` (`rm -rf ~` errors)
- [x] `trash` is pinned `=5.4.2` and used only behind `TrashBackend` (adr/0019 §4). At activation, re-check RUSTSEC and upstream status; if a fork or own backends are needed, record the choice in a new ADR

## Implementation Steps
- [x] Add `trash_fallback` handling against T016 config
- [x] Implement `TrashBackend` trait (real: `trash` crate; test: fake)
- [x] Implement rm
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Verified:** `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace` green
  (335 tests); `scripts/check-dep-direction.sh` ok. New `crates/clifexp-engine/tests/rm.rs` (19 tests on tempdirs with `LocalFs`, a
  moving/failing `FakeTrash` that records calls, a `SafeFs` that refuses every mutation for the `/` guard, `MemFs` without TRASH):
  trash file/tree + journal ids, dir without -r in every mode, `--permanent` file without prompt, `-f`/`-rf` never ask and never call the
  trash (also with `delete_mode = "permanent"`), missing operands, fallback prompt (exact text, No keeps, Yes deletes, Cancel 130, All once),
  fallback permanent (warning) and error, `--trash -f`, `--trash` vs permanent mode, `--trash --permanent` usage error, `-r --permanent`
  asks, guards for `~`, `.`, `..`, `../..` with `-rf` and `--no-preserve-root`, symlinked alias of the cwd, `/` refused with `-rf`/`--trash`,
  pure `protection()` rules for Unix/macOS/Windows (`C:\`, `c:/`, `\\?\C:\`, UNC), cancel between operands, link to a dir, partial delete
  with a read-only subdir, `--help` text. Core `warnings_override_the_success_message_and_reach_messages`. Platform
  `system_trash_moves_a_file_into_the_os_trash` (`#[ignore]`, run locally with `--include-ignored` on Fedora 42: the item appeared in
  `os_limited::list()` and was purged).
- **Activation check (adr/0019 §4):** `cargo deny check advisories` on 2026-12-23 shows no advisory for `trash` 5.4.2, so it stays pinned
  `=5.4.2` behind `TrashBackend`; no fork, no new ADR. The same run fails on RUSTSEC-2026-0706 (git2 0.21 `DiffBinaryFile::data()`
  unsound), which predates this task and is not used by the code (no diff API until v1.5 T090).
- **KB Consulted:** EvolusKB none applicable; docs.rs/trash 5.4.2 source (`delete`, `canonicalize_paths`, `os_limited`).
- **Changes:** platform `trash::{TrashBackend, TrashedItem, SystemTrash, NoTrash}`; engine `builtins::rm::{Rm, Protected, protection}`,
  `ExecContext.trash` (default `NoTrash`), `Output::warn` + `CommandOutcome.warnings`; core `RunCommandHandler` injects `SystemTrash`
  (`with_trash` for tests) and routes warnings.
- **Deviations:** the fallback prompt text drops the trailing `[y/N]` because both frontends render the key hints themselves. The cwd
  itself is guarded too (GNU refuses `.`). `--no-preserve-root` lifts every guard, as adr/0007 words it.
- **Decisions:** specs/command-language.md §4 "Remove builtin (T036)"; filesystem-platform.md §5.
- **Next:** T037 find and grep.
