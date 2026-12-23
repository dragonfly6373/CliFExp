# [T047] Desktop image modal overlay (`egui` GPU texture + thumbnail filmstrip)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Antigravity Agent
- **Branch:** task/T047-image-modal-overlay
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 4: Floating Image Modal)
- **Canonical KB Docs:** Upstream: docs.rs/egui (TextureHandle, Image)
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0020-desktop-gui-egui-eframe.md
- **UI Design Reference:** project-info/ui-design/png/2_image_preview.png, project-info/ui-design/PencilDesign.epgz
- **Depends on:** T046, T044, T028
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Render the floating Desktop image preview modal over a dimmed Explorer backdrop per `project-info/ui-design/png/2_image_preview.png`: centered GPU-textured image (`egui::TextureHandle`) with aspect-ratio fit, `<` and `>` side navigation arrows, floating bottom pill toolbar (zoom out, zoom %, zoom in, fit, rotate, fullscreen), bottom thumbnail filmstrip dock showing sibling images in the folder with key hints (`h / ← previous · l / → next · + zoom in · 0 fit · Esc close preview`) and `i of n` counter, plus loading/error states.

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
