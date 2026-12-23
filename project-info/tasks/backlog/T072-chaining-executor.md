# [T072] Chaining executor for `&&` and `;` with single-transaction journaling

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T072-chaining-executor
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 7: Selection, Variables & Chaining)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/command-language.md, project-info/specs/architecture.md; project-info/adr/0005-in-process-command-engine.md
- **Depends on:** T071
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Remove the v1.0 chaining gate. Execute AndOr lists sequentially on one worker with `&&` short-circuit semantics, merge all FsOps into one Transaction, refresh the explorer once at the end, and
report the failure point. A trailing `&` keeps its v2.0 gate.

## Acceptance Criteria
- [ ] Integration test: `mkdir -p dist && mv $SEL dist/` (the BRD example) succeeds and journals one transaction
- [ ] `false-ish && b` skips b; `a ; b` runs b after a fails
- [ ] Ctrl+C cancels the remaining commands in the chain
- [ ] `mkdir -p dist && cp *.pdf dist/ && cd dist` (BRD v2.1 FR-2.3 example) leaves the explorer in `dist`, and a `cd` mid-chain changes the cwd for the following commands

## Implementation Steps
- [ ] Executor changes
- [ ] Journal merging
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
