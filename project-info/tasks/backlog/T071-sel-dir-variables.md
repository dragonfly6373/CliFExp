# [T071] `$SEL`, `$SEL<n>`, `$DIR` expansion

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T071-sel-dir-variables
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 7: Selection, Variables & Chaining)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/command-language.md; project-info/adr/0005-in-process-command-engine.md
- **Depends on:** T070, T031
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Feed the selection and cwd into `ExecContext` and implement `$SEL` (array semantics, one word per path, never re-split), `$SEL1..n` and `$DIR`, with the empty-selection error and the
`sel_fallback_to_cursor` option.

## Acceptance Criteria
- [ ] Tests: paths with spaces and quotes, an empty selection error, `"$SEL"` inside double quotes still yields multiple words (documented choice), `$SEL2` out of range error
- [ ] FS integration test: `cp $SEL ./backup/`

## Implementation Steps
- [ ] Extend the Expander vars
- [ ] Tests
- [ ] Update the help/docs

## Session Notes & Progress Ledger
_No sessions yet._
