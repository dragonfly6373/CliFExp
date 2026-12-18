# [T035] File builtins: cp, mv, mkdir, touch

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T035-builtins-file-ops
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/fs_extra, docs.rs/filetime
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/filesystem-platform.md, .project-info/specs/architecture.md; .project-info/adr/0005-in-process-command-engine.md
- **Depends on:** T033, T021
- **Status:** Backlog

## Objective
Implement `cp` (-r -n -f -v -p -i), `mv` (rename, then a cross-device fallback via verified copy+delete; case-only rename via a temp name),
`mkdir` (-p -v) and `touch` (-c), with conflict prompts, Windows hidden-on-create, cooperative cancellation (1 MB copy chunks), and FsOp journaling.
Partial failures are reported as described in the spec.

## Acceptance Criteria
- [ ] Tempdir tests: copy file→file, file→dir, multiple→dir, dir without -r (error), -r trees with symlinks (copied as links), -n/-f/-i behaviors via a scripted Prompter
- [ ] mv: same-dir rename, into a dir, overwrite prompt, case-only rename (tested on macOS/Windows CI)
- [ ] A cross-device fallback test using an injectable `rename` that fails with EXDEV
- [ ] Cancel mid-copy leaves no partial destination file (the temp file is removed)
- [ ] Each successful op appears in the journal with the correct FsOp variant

## Implementation Steps
- [ ] Implement copy with progress hooks (used later by v2.0 jobs) and cancellation
- [ ] Implement mv with the fallbacks
- [ ] mkdir/touch with hidden-on-create
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
