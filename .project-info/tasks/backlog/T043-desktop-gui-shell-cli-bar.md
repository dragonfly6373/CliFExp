# [T043] Scaffold `clifexp` Desktop GUI (`eframe`/`egui`) shell and integrated CLI bar

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Antigravity Agent
- **Branch:** dev/phase2.5-desktop
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2.5: Desktop GUI Shell)
- **Canonical KB Docs:** Upstream: docs.rs/eframe, docs.rs/egui
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md, .project-info/specs/architecture.md; .project-info/adr/0020-desktop-gui-egui-eframe.md
- **Depends on:** T042
- **Status:** Backlog

## Objective
Implement the primary `clifexp` native desktop application using `eframe` + `egui`: native window lifecycle, `egui::Context::request_repaint()` bridge from `WorkerPool`, top clickable tab bar (pinned Explorer + doc/output tabs), bottom status bar, and persistent integrated bottom CLI bar (`:` command mode and `/` filter/search mode with keyboard + mouse focus and history).

## Acceptance Criteria
- [ ] `clifexp` launches as a native desktop window on Linux, macOS, and Windows
- [ ] Worker events wake the UI via `request_repaint()` with zero idle spinning
- [ ] Top tab bar supports switching/closing tabs by click and keyboard (`Ctrl+Tab`, `Alt+1..9`)
- [ ] Bottom CLI bar supports `:` command entry, `/` live filter, history (`Up`/`Down`), `Esc`, and `Enter`

## Implementation Steps
- [ ] Add `eframe` / `egui` dependencies (after user approval) to workspace `Cargo.toml` and `crates/clifexp`
- [ ] Implement `CliFExpApp: eframe::App` wiring `clifexp-core::AppState`, `WorkerPool`, and `AppEvent` drain + repaint callback
- [ ] Render top tab bar, bottom status bar, and integrated CLI bar with `egui` keyboard/mouse mapping

## Session Notes & Progress Ledger
_No sessions yet._

