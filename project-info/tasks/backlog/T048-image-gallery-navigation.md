# [T048] Gallery navigation, filter interplay and status segment

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T048-image-gallery-navigation
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 4: Floating Image Modal)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/command-language.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0020-desktop-gui-egui-eframe.md
- **UI Design Reference:** project-info/ui-design/png/2_image_preview.png, project-info/ui-design/PencilDesign.epgz
- **Depends on:** T047, T025, T040
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement the gallery over the Explorer's images (current sort, filter and hidden toggle): n/→/l and p/←/h with wraparound, `:next`/`:prev`, `/query` filtering
the gallery inside the modal, Esc moving the explorer cursor to the last viewed image, and the status segment `<file> (i/n) · W×H · protocol`.

## Acceptance Criteria
- [ ] update() tests: wraparound, a gallery of a single image, filter reducing the gallery, Esc cursor sync
- [ ] `:open other.png` while the modal is open replaces the image. `:open doc.md` closes the modal and opens a tab
- [ ] Holding `n` across 50 images never queues more than 1 visible decode plus prefetch (stale results dropped)

## Implementation Steps
- [ ] Build the gallery list from ExplorerState at modal open and keep it in sync on reload
- [ ] Key and command handling
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
