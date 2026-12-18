# [T034] Navigation builtins: cd, pwd, ls

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T034-builtins-navigation
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/filesystem-platform.md; .project-info/adr/0006-command-output-routing.md
- **Depends on:** T033
- **Status:** Backlog

## Objective
Implement `cd` (no arg → home, `-` → previous dir, drive letters on Windows), `pwd`, and `ls` with `-l -a -h -1 -R` per the semantics in
command-language.md §4. A bare `ls`/`ls -a` affects the explorer; listings with paths, `-l` or `-R` print to Output in GNU-like format.

## Acceptance Criteria
- [ ] Tempdir integration tests for each flag combination and error (missing dir, not a dir, permission denied)
- [ ] `cd -` toggles between two dirs. `cd` to a file errors with `cd: <p>: not a directory`
- [ ] `ls -l` columns align and reuse the T022 formatters
- [ ] Windows CI: `cd C:\` and `cd /c/` both land in the drive root

## Implementation Steps
- [ ] Implement the builtins in `clifexp-engine::builtins::nav`
- [ ] UI effect `SetCwd` handled in the app
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
