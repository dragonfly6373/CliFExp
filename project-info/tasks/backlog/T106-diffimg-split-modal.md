# [T106] `:diffimg` split image modal with synchronized zoom/pan

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T106-diffimg-split-modal
- **Parent Plan:** [project-info/plans/v2.0-concurrency-layouts.md] (Phase 11: Jobs & Split Layouts)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md; project-info/adr/0008-image-rendering-ratatui-image.md
- **Depends on:** T081, T070, T094
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
With exactly two images selected (or the current one and the next), `:diffimg` opens a split modal showing both images with synchronized zoom/pan and a footer with the dimension and size deltas (product-scope A3).

## Acceptance Criteria
- [ ] Manual verification on Kitty and halfblocks; snapshot on halfblocks
- [ ] Error when the selection is not exactly two images

## Implementation Steps
- [ ] Modal variant
- [ ] Synchronized view state
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
