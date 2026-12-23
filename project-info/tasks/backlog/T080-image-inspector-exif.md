# [T080] Image inspector footer and EXIF panel

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T080-image-inspector-exif
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 9: Media & Data Tools)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/kamadak-exif
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md; project-info/adr/0008-image-rendering-ratatui-image.md
- **Depends on:** T065
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Add footer line 2 to the image modal: `W×H · ColorType · file size · EXIF summary` (camera, date taken, exposure, GPS present). `i` toggles a side panel listing all EXIF tags. EXIF is read on the decode worker (FR-3.4).

## Acceptance Criteria
- [ ] Snapshots with and without EXIF (fixtures with known EXIF), and with the panel open
- [ ] Malformed EXIF is ignored gracefully

## Implementation Steps
- [ ] Extend the decode result
- [ ] Render the footer and panel
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
