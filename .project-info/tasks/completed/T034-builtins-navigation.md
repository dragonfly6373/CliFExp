# [T034] Navigation builtins: cd, pwd, ls

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/filesystem-platform.md; .project-info/adr/0006-command-output-routing.md
- **Depends on:** T033
- **Status:** Completed (user asked to run all of Phase 3, 2026-12-23)

## Objective
Implement `cd` (no arg → home, `-` → previous dir, drive letters on Windows), `pwd`, and `ls` with `-l -a -h -1 -R` per the semantics in
command-language.md §4. A bare `ls`/`ls -a` affects the explorer; listings with paths, `-l` or `-R` print to Output in GNU-like format.

## Acceptance Criteria
- [x] Tempdir integration tests for each flag combination and error (missing dir, not a dir, permission denied)
- [x] `cd -` toggles between two dirs. `cd` to a file errors with `cd: <p>: not a directory`
- [x] `ls -l` columns align and reuse the T022 formatters
- [ ] Windows CI: `cd C:\` and `cd /c/` both land in the drive root (test written, `#[cfg(windows)]`; runs once the branch reaches CI)

## Implementation Steps
- [x] Implement the builtins in `clifexp-engine::builtins::nav`
- [x] UI effect `SetCwd` handled in the app
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Verified:** clippy `-D warnings` clean; `cargo test --workspace` green. New `crates/clifexp-engine/tests/nav.rs` (11 tests on a tempdir
  through `LocalFs`: pwd, cd home/relative/`~`/`-`/OLDPWD unset, cd errors incl. permission denied (Unix, skipped as root), bare ls
  effects, listings with files first and headers, `-l` column alignment and byte/`-h` sizes, symlink target, `-R` depth limit, missing
  operands, Windows drive roots (`#[cfg(windows)]`, CI only)). Core test for `SetShowHidden` and `oldpwd` in the request.
- **Changes:** `builtins::{nav, fsutil}`; `ExecContext.{oldpwd, utc_offset_secs}`; `UiEffect::SetShowHidden`; `CommandRequest.{oldpwd,
  utc_offset_secs}`; core `Config.utc_offset_secs` (set by the desktop app; the TUI keeps 0 = UTC).
- **Decisions:** recorded in specs/command-language.md §4 "Navigation builtins (T034)". The existing `ChangeDir` effect is the plan's `SetCwd`.
- **Next:** T035 file builtins.
