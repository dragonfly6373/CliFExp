# [T044] Desktop Explorer table and resizable Preview pane (`egui`)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Antigravity Agent
- **Branch:** dev/phase2.5-desktop
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2.5: Desktop GUI Shell)
- **Canonical KB Docs:** Upstream: docs.rs/egui, docs.rs/egui_extras (TableBuilder), docs.rs/egui_material_icons
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md §3, .project-info/specs/git-integration.md; .project-info/adr/0020-desktop-gui-egui-eframe.md
- **UI Design Reference:** .project-info/ui-design/png/1_explorer.png, .project-info/ui-design/PencilDesign.epgz
- **Depends on:** T043
- **Status:** Backlog

## Objective
Build the Desktop GUI Explorer view in `crates/clifexp` matching `.project-info/ui-design/png/1_explorer.png`: virtualized file list (`Name` with file-type color icons, filter match highlights, symlink target & Git badge; `Size` with folder item counts / human sizes; `Type` label; `Modified` relative/short date), list/grid view support, single-click select + double-click/Enter open, full keyboard navigation, live `/` filter, and optional split preview pane.

## Acceptance Criteria
- [ ] Virtualized rendering handles 10,000-entry directories smoothly without UI lag
- [ ] Single-click selects row and triggers debounced preview; double-click or `Enter`/`l` opens entry or enters directory
- [ ] Git status badges (`M`, `U`, `S`, `!`) and branch label render accurately
- [ ] Resizable preview pane displays directory, text, image, and metadata previews

## Implementation Steps
- [ ] Implement virtualized Explorer table with sortable column headers, `egui_material_icons` file-type icons, Git badges, and filter highlights
- [ ] Wire mouse (click, double-click, back/parent button) and keyboard (`j`/`k`, arrows, `Enter`, `Backspace`, `.`, `r`, `~`)
- [ ] Implement resizable `SidePanel::right` preview pane consuming `PreviewContent`

## Session Notes & Progress Ledger
_No sessions yet._

