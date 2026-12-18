# [T047] Image modal overlay render and per-protocol cleanup

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T047-image-modal-overlay
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 4: Floating Image Modal)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/ratatui-image (StatefulImage)
- **Local Specs & ADRs:** .project-info/specs/previews-and-renderers.md, .project-info/specs/ui-layout-and-state.md; .project-info/adr/0008-image-rendering-ratatui-image.md
- **Depends on:** T046, T024, T028
- **Status:** Backlog

## Objective
Render the centered modal (80%×80%, min 20×8, rounded border, title, footer controls) over the Explorer using `Clear` + `StatefulImage`, with a loading spinner
and an error body. Verify that closing or switching images leaves no graphics residue on Kitty, Sixel and iTerm2, and handle terminal resizes.

## Acceptance Criteria
- [ ] Halfblocks snapshot of the modal frame (border, title, footer, spinner state, error state)
- [ ] Manual verification per protocol (Kitty, WezTerm/iTerm2, Windows Terminal sixel): open → close → no residue; open → resize → correct re-fit (recorded in notes with terminal versions)
- [ ] Opening an image from a doc tab switches to tab 1 first (update() test)

## Implementation Steps
- [ ] Implement the modal widget
- [ ] Investigate and implement the cleanup for each protocol (explicit Kitty delete; sixel area overwrite)
- [ ] Snapshots and manual checks

## Session Notes & Progress Ledger
_No sessions yet._
