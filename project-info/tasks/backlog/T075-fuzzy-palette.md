# [T075] Fuzzy autocomplete palette popup

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T075-fuzzy-palette
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 8: Fuzzy Palette & Undo)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/nucleo-matcher
- **Local Specs & ADRs:** project-info/specs/command-language.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0005-in-process-command-engine.md
- **Depends on:** T041, T072
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Replace the common-prefix completion UX with a floating palette (at most 10 rows) above the CLI. It ranks commands/UI commands, flags of the current command, paths, bookmark names and `$` variables
with nucleo-matcher, opens as you type after a 50 ms idle (or on `Tab`), and is navigated with `Tab`/`↓`/`↑`, accepted with `Enter` and dismissed with `Esc` (FR-2.4).

## Acceptance Criteria
- [ ] Snapshot of the palette in each candidate category
- [ ] Ranking tests (exact prefix > fuzzy) and a keystroke-to-render time < 5 ms with 10k path candidates
- [ ] Accepting a path candidate quotes it when needed

## Implementation Steps
- [ ] Reuse the T041 providers and add scoring
- [ ] Palette overlay widget plus the CLI keymap changes
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
