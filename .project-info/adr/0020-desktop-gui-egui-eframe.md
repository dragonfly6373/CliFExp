# ADR 0020: Cross-Platform Desktop GUI with egui/eframe and Companion TUI Binary

- **Status:** Accepted
- **Date:** 2026-12-21
- **Deciders:** nguyen.dang@evolus.vn, Antigravity Agent
- **Supersedes (for primary app):** adr/0001 (ratatui/crossterm as primary UI), adr/0008 (ratatui-image terminal protocols), adr/0014 (ASCII terminal image fallback)
- **Amends:** adr/0002 (workspace crate layout), adr/0009 (StyledDoc viewer target)

## Context
The product goal has been redefined from a pure terminal (TUI) application to a **cross-platform Desktop GUI File Explorer with an integrated CLI command bar** running natively on Linux, macOS, and Windows.

Because `clifexp-platform`, `clifexp-engine`, and `clifexp-render` were already designed with strict UI-agnostic boundaries (adr/0002, adr/0009, adr/0015), all core filesystem, Git, classification, command-engine, and document-rendering logic can be reused directly. The existing `ratatui`/`crossterm` terminal UI is still valuable for headless/SSH workflows and will be kept as a separate companion binary (`clifexp-tui`).

## Decision
1. **Desktop GUI stack (`egui` + `eframe` + `egui_material_icons`):**
   - The primary `clifexp` application is a 100% pure Rust native desktop app built on `eframe` / `egui` (GPU-accelerated immediate-mode GUI).
   - UI icons (header toolbar, Places/Devices sidebar, tab bar, file-type icons, image modal controls, CLI prompt) use `egui_material_icons`, which embeds the Material Icons `.ttf` font directly into the binary with zero external asset dependencies.
   - Supports full mouse interaction (click, double-click, scroll, drag-resize preview split, clickable tabs/links/TOC) alongside full keyboard-first navigation and the integrated bottom CLI command bar (`:` command mode, `/` filter/search mode).
   - No WebView, Electron, or external runtime dependencies.

2. **Dual-frontend workspace layout (amends adr/0002):**
   - `clifexp-platform`: `VirtualFs`, paths, hidden attrs, metadata, directory listing, Git status, config, trash, clipboard (UI-agnostic).
   - `clifexp-engine`: command lexer, parser, expansion, builtins, `FsOp` journal (UI-agnostic).
   - `clifexp-render`: file classification (`classify`) and format → `StyledDoc` renderers (UI-agnostic).
   - `clifexp-core` (extracted from current `crates/clifexp/src/state` + `event` + `preview`): shared UI-agnostic `AppState`, `TabSet`, `ExplorerState`, `CliState`, pure `update()`, `WorkerPool`, and `Effect` handlers.
   - `clifexp` (primary binary): `eframe`/`egui` desktop GUI frontend (window lifecycle, `egui` Explorer table, resizable preview pane, integrated bottom CLI bar, GPU image modal, `DocViewer` rendering `StyledDoc` via `egui::text::LayoutJob`).
   - `clifexp-tui` (companion binary): preserves the existing `ratatui` + `crossterm` terminal UI and terminal lifecycle guard.

3. **Event loop & repaint integration:**
   - The worker pool continues to run on `std::thread` with `crossbeam-channel` (adr/0003).
   - In `clifexp` (desktop), a lightweight bridge notifies `egui::Context::request_repaint()` whenever a worker sends an `AppEvent`, so the UI stays reactive at zero idle CPU.

4. **Image & Document rendering in Desktop GUI:**
   - **Images:** Decoded on worker threads via the `image` crate (`png`, `jpeg`, `gif`, `webp`, `bmp`) into RGBA pixel buffers, uploaded as `egui::TextureHandle` on the UI thread, and cached per `(path, size)`. Terminal graphics protocols (adr/0008) and ASCII fallback (adr/0014) are no longer needed for the desktop app and apply only to `clifexp-tui`.
   - **Documents:** `clifexp-render` continues producing `StyledDoc` (adr/0009). The desktop `DocViewer` maps `StyledDoc` spans to `egui::text::LayoutJob` with native smooth scrolling, text selection, clickable links, search highlights, and a collapsible TOC side panel.

## Alternatives Considered
- **Tauri v2 (Rust + Web frontend):** Rich web ecosystem, but introduces a JS/TS toolchain, Node/npm build pipeline, and OS WebView differences. `egui`/`eframe` keeps the project 100% pure Rust with a single Cargo build and smaller packaging footprint.
- **iced / GPUI / Slint:** Viable pure-Rust options, but `egui`/`eframe` provides the fastest iteration for data-dense developer tools (virtualized tables, split panes, floating modals, custom text layouts) with mature Linux/macOS/Windows support.
- **Dropping TUI entirely:** Rejected by decision; keeping `clifexp-tui` preserves completed Phase 1/2 TUI work for terminal/SSH users at low maintenance cost because both frontends share the same core crates.

## Consequences
- `clifexp` desktop binary requires standard OS GUI libraries (X11/Wayland + OpenGL/Vulkan on Linux, AppKit/Metal on macOS, Win32/DirectX/OpenGL on Windows); `clifexp-tui` remains a first-class, actively maintained single static binary (including Linux musl) for headless Linux servers and SSH environments without GUI.
- Phase 2.5 (`T042`–`T044`) is added to the v1.0 MVP plan to split `clifexp-tui` / shared `clifexp-core` and build the `eframe`/`egui` desktop shell, Explorer, Preview, and integrated CLI bar.
- Phase 4 and Phase 5 keep both frontends in sync: shared workers/renderers (`T046`, `T048`, `StyledDoc`) serve both binaries, while `T045` and `T049` remain active TUI tasks for `clifexp-tui`.

