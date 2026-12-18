# [T041] Tab completion (common prefix) for commands, flags, paths

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T041-cli-tab-completion
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/command-language.md; .project-info/adr/0005-in-process-command-engine.md
- **Depends on:** T032, T014
- **Status:** Backlog

## Objective
Implement `Tab` in the CLI: complete the command name at word 0, flags of the current builtin when the word starts with `-`, and otherwise paths
relative to the cwd (quoting spaces, adding a trailing separator for dirs). Multiple candidates → complete the common prefix and show up to 8 candidates in the status line.
This is the base for the v1.5 fuzzy palette.

## Acceptance Criteria
- [ ] Tests: `c<Tab>` → candidates cd/cp; `cp -<Tab>` lists flags; a path with spaces is completed with quoting; hidden files only when the prefix starts with `.`
- [ ] Completion is computed synchronously within 5 ms for a 10k dir (uses the cached listing when the path is the cwd)

## Implementation Steps
- [ ] Implement the completion provider in the engine (pure function plus an fs listing provider)
- [ ] Wire it to the CLI key handling
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
