# [T043] Scaffold `clifexp` Desktop GUI (`eframe`/`egui`) shell and integrated CLI bar

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Antigravity Agent
- **Branch:** dev/phase2.5-desktop
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2.5: Desktop GUI Shell)
- **Canonical KB Docs:** Upstream: docs.rs/eframe, docs.rs/egui, docs.rs/egui_material_icons
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md, .project-info/specs/architecture.md; .project-info/adr/0020-desktop-gui-egui-eframe.md
- **UI Design Reference:** .project-info/ui-design/png/1_explorer.png, .project-info/ui-design/png/3_command_autocomplete.png, .project-info/ui-design/PencilDesign.epgz
- **Depends on:** T042
- **Status:** Backlog

## Objective
Implement the primary `clifexp` native desktop application using `eframe` + `egui` following `.project-info/ui-design/png/1_explorer.png`: native window lifecycle, `egui::Context::request_repaint()` bridge from `WorkerPool`, header toolbar (app icon, back/forward history, interactive path breadcrumbs, centered folder title + path, search button, list/grid view toggle, menu), top clickable tab bar (pinned Explorer + closable doc tabs + `Output` tab + shortcut hints), left Places/Devices sidebar with bottom disk-space bar, bottom mode-badged status bar (`NORMAL`/`VIEWER`/`COMMAND`/`PREVIEW` + right-aligned sort/hidden/tab/item segments), and persistent integrated bottom CLI bar (`:` command mode and `/` filter/search mode).

## Acceptance Criteria
- [ ] `clifexp` launches as a native desktop window on Linux, macOS, and Windows
- [ ] Worker events wake the UI via `request_repaint()` with zero idle spinning
- [ ] Top tab bar supports switching/closing tabs by click and keyboard (`Ctrl+Tab`, `Alt+1..9`)
- [ ] Bottom CLI bar supports `:` command entry, `/` live filter, history (`Up`/`Down`), `Esc`, and `Enter`

## Implementation Steps
- [ ] Add `eframe`, `egui`, and `egui_material_icons` (embeds the Material Icons `.ttf` font directly) dependencies (after user approval) to workspace `Cargo.toml` and `crates/clifexp`
- [ ] Initialize `egui_material_icons::initialize(&cc.egui_ctx)` at startup and implement `CliFExpApp: eframe::App` wiring `clifexp-core::AppState`, `WorkerPool`, and `AppEvent` drain + repaint callback
- [ ] Render header toolbar, top tab bar, Places/Devices sidebar, bottom status bar, and integrated CLI bar using `egui_material_icons` glyphs with keyboard/mouse mapping

## Session Notes & Progress Ledger
_No sessions yet._

