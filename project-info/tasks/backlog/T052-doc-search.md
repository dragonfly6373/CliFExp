# [T052] In-document search with highlight and n/N

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T052-doc-search
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/command-language.md; —
- **Depends on:** T051
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `/query` in doc tabs: smart-case literal search across line texts (spanning style boundaries), highlighting all matches and the current one in the accent style,
`n`/`N` navigation with wraparound, the `match i/n` status, and Esc to clear.

adr/0023: on the desktop, search runs in document windows through a find bar opened by `/` in the window (the main CLI is not used there); in the TUI it stays on the CLI `/` in document tabs.

## Acceptance Criteria
- [ ] Tests: a match spanning two styled spans; smart case; no match → message; wraparound
- [ ] Searching a 100k-line doc takes < 30 ms (bench)
- [ ] Snapshot of the highlighted view

## Implementation Steps
- [ ] Build a flattened text index per line, mapping char offsets to spans
- [ ] Overlay the highlight in the viewer
- [ ] Tests and bench

## Session Notes & Progress Ledger
_No sessions yet._
