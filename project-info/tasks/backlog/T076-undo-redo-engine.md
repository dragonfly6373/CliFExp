# [T076] Undo/redo engine with inverse ops and precondition checks

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T076-undo-redo-engine
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 8: Fuzzy Palette & Undo)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/command-language.md, project-info/specs/architecture.md; project-info/adr/0005-in-process-command-engine.md, project-info/adr/0007-delete-safety-trash-default.md
- **Depends on:** T072
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `:undo`/`:redo` over the session Transaction stack (at most 100): compute the inverse FsOps (Copy → trash the copy, Move → move back, Create → trash it if unchanged, Trash → restore via T077),
verify the preconditions (target absent, source unchanged by mtime/size) before applying anything, apply all-or-report, and push to the redo stack. DeletePermanent is non-reversible with a clear message.
If the semantics deviate from the spec, write a new ADR.

## Acceptance Criteria
- [ ] Round-trip tests for each op type, including chained transactions
- [ ] A changed precondition → refusal with the stack unchanged (test)
- [ ] A new mutation clears the redo stack

## Implementation Steps
- [ ] Implement the inverse computation and precondition checker
- [ ] Commands and messages
- [ ] Tests on 3 OSes

## Session Notes & Progress Ledger
_No sessions yet._
