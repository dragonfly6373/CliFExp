# [T035] File builtins: cp, mv, mkdir, touch

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/fs_extra, docs.rs/filetime
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/filesystem-platform.md, .project-info/specs/architecture.md; .project-info/adr/0005-in-process-command-engine.md
- **Depends on:** T033, T021
- **Status:** Completed (user asked to run all of Phase 3, 2026-12-23)

## Objective
Implement `cp` (-r -n -f -v -p -i), `mv` (rename, then a cross-device fallback via verified copy+delete; case-only rename via a temp name),
`mkdir` (-p -v) and `touch` (-c), with conflict prompts, Windows hidden-on-create, cooperative cancellation (1 MB copy chunks), and FsOp journaling.
Partial failures are reported as described in the spec.

## Acceptance Criteria
- [x] Tempdir tests: copy file→file, file→dir, multiple→dir, dir without -r (error), -r trees with symlinks (copied as links), -n/-f/-i behaviors via a scripted Prompter
- [x] mv: same-dir rename, into a dir, overwrite prompt, case-only rename (tested on macOS/Windows CI)
- [x] A cross-device fallback test using an injectable `rename` that fails with EXDEV
- [x] Cancel mid-copy leaves no partial destination file (the temp file is removed)
- [x] Each successful op appears in the journal with the correct FsOp variant

## Implementation Steps
- [x] Implement copy with progress hooks (used later by v2.0 jobs) and cancellation
- [x] Implement mv with the fallbacks
- [x] mkdir/touch with hidden-on-create
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Verified:** clippy `-D warnings` clean; `cargo test --workspace` green (314 tests). New `crates/clifexp-engine/tests/fileops.rs`
  (10 tests on a tempdir with `LocalFs` and a delegating `HookFs`: cp file/dir/multiple targets and operand errors, `-r` trees,
  symlinks copied as links (Unix), `-n`/`-f`/default prompt with No/Yes/All/Cancel via `ScriptedPrompter`, `-p` mtime, cancel mid-copy
  leaves no destination or part file, mv rename/into dir/prompt/into itself, EXDEV fallback for a file and a tree, mkdir/-p journaling,
  touch create/update/-c). `#[cfg(any(windows, target_os = "macos"))]` case-only rename and `#[cfg(windows)]` hidden-on-create tests run in CI only.
- **Changes:** `builtins::{fileops, copy}`; platform `VirtualFs::{symlink, set_permissions}` defaults + `LocalFs` impls; `LocalFs::set_times` opens read-only (Unix) / with FILE_WRITE_ATTRIBUTES + backup semantics (Windows).
- **Decisions:** specs/command-language.md §4 "File builtins (T035)". Progress hooks exist in `copy::copy_file` for v2.0 jobs.
- **Next:** T036 rm with trash.
