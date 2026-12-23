# [T081] Image zoom and pan

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T081-image-zoom-pan
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 9: Media & Data Tools)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0008-image-rendering-ratatui-image.md
- **Depends on:** T080
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement zoom (`+`/`-` in 25% steps, `0` = fit, `:zoom <pct>` 10–800) and pan (`Ctrl+h/j/k/l` and `Ctrl+Arrows` in 10% steps; plain `h`/`l`/`←`/`→`/`p`/`n` stay previous/next at any zoom, PO-approved A17) by cropping the source region before resize and encode, with a cached
full-resolution decode and a zoom indicator in the footer.

## Acceptance Criteria
- [ ] update() tests for the zoom/pan clamps
- [ ] Zoom keystroke → frame < 100 ms for a 12 MP image (bench)
- [ ] Manual verification on Kitty and halfblocks

## Implementation Steps
- [ ] Extend the modal state
- [ ] Implement the crop pipeline
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
