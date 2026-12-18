# [T040] UI commands and context matrix

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T040-ui-commands-context-matrix
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/ui-layout-and-state.md; .project-info/adr/0004-state-machine-update-effects.md
- **Depends on:** T033, T028, T017
- **Status:** Backlog

## Objective
Implement the UI command set and its context-dependent behavior from command-language.md §5: `:next :n :prev :p :open :close :q :quit :qa :tab <n|file> :tabnew <file>
:tabclose :sort :hidden :reload :help :messages :log`, plus `:vsplit`/`:diffimg` stubs returning the release message. UI commands execute in update() (no worker).

## Acceptance Criteria
- [ ] One update() test per cell of the context matrix (Explorer × ImageModal × DocumentTab) as specified
- [ ] Keymap ↔ command parity test (from T015) passes against the real registry
- [ ] FR-1.2b: `:tabnew <file>` == `:tab <file>`. A bare `:tabnew` shows exactly `Usage: :tabnew <file> (multiple Explorer tabs are not supported)`. An image goes to the floating modal. Directories, archives and binaries give `cannot open <kind> in a tab: <file>`. A doc/data file opens a tab (tests for each case in all three contexts)
- [ ] The Explorer tab can't be closed or duplicated (FR-1.2a)
- [ ] `:tab 99` with 3 tabs gives the error `no tab 99`. `:tabclose` in the Explorer gives the error `cannot close Explorer`

## Implementation Steps
- [ ] Route `:`-prefixed or UI-named commands to an in-process UI command table
- [ ] Implement each command
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
