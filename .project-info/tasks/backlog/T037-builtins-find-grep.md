# [T037] Search builtins: find, grep

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T037-builtins-find-grep
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/walkdir, docs.rs/ignore, docs.rs/grep-searcher, docs.rs/grep-regex
- **Local Specs & ADRs:** .project-info/specs/command-language.md; .project-info/adr/0006-command-output-routing.md
- **Depends on:** T033
- **Status:** Backlog

## Objective
Implement `find` with `-name -iname -type -maxdepth -mindepth -size -newer` (plus `--gitignore`), and `grep` with `-r -i -n -l -c -v -w -F -E --include --exclude -m`,
using grep-searcher and skipping binary files. Both honor cancellation and stream results. Output lines carry `Link { path, line }` metadata for T058.

## Acceptance Criteria
- [ ] Tempdir tests for each predicate/flag, including unicode content, CRLF files, binary skip and a no-match exit status
- [ ] `grep -r` over 10k files (generated) completes and can be cancelled within 100 ms of Ctrl+C
- [ ] Output format `path:line:text` with paths relative to the cwd

## Implementation Steps
- [ ] Implement the find predicate tree (a simple AND list; `-o` is out of scope)
- [ ] Implement grep with a `Sink` that pushes to Output with links
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
