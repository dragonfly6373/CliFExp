# [T058] Output-tab result links (Enter opens file at line)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T058-output-result-links
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/command-language.md; project-info/adr/0006-command-output-routing.md
- **Depends on:** T037, T051, T053
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Make `grep`/`find` results in the Output tab actionable. The viewer gets a line cursor in link-bearing docs, and `Enter` opens the linked file in a tab (code renderer) scrolled to the line
(or reveals the path in the Explorer for directories).

adr/0023: on the desktop the linked file opens in a document window scrolled to the line (or focuses its window and scrolls); in the TUI it opens a tab as written.

## Acceptance Criteria
- [ ] update() test: Enter on a `grep -n` line opens a tab with `scroll` set to that line (centered)
- [ ] Enter on a `find` directory result changes the cwd and focuses the Explorer
- [ ] Snapshot showing the line cursor

## Implementation Steps
- [ ] Add the optional cursor mode to DocViewer when the doc has links
- [ ] Implement the open-at-line plumbing (`Effect::RenderDoc` with an initial anchor)
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
