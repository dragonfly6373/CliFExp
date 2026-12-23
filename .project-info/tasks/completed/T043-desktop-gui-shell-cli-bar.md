# [T043] Scaffold `clifexp` Desktop GUI (`eframe`/`egui`) shell and integrated CLI bar

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase2.5-desktop
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2.5: Desktop GUI Shell)
- **Canonical KB Docs:** Upstream: docs.rs/eframe, docs.rs/egui, docs.rs/egui_material_icons
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md, .project-info/specs/architecture.md; .project-info/adr/0020-desktop-gui-egui-eframe.md
- **UI Design Reference:** .project-info/ui-design/png/1_explorer.png, .project-info/ui-design/png/3_command_autocomplete.png, .project-info/ui-design/PencilDesign.epgz
- **Depends on:** T042
- **Status:** Completed (user-approved 2026-12-23)

## Objective
Implement the primary `clifexp` native desktop application using `eframe` + `egui` following `.project-info/ui-design/png/1_explorer.png`: native window lifecycle, `egui::Context::request_repaint()` bridge from `WorkerPool`, header toolbar (app icon, back/forward history, interactive path breadcrumbs, centered folder title + path, search button, list/grid view toggle, menu), top clickable tab bar (pinned Explorer + closable doc tabs + `Output` tab + shortcut hints), left Places/Devices sidebar with bottom disk-space bar, bottom mode-badged status bar (`NORMAL`/`VIEWER`/`COMMAND`/`PREVIEW` + right-aligned sort/hidden/tab/item segments), and persistent integrated bottom CLI bar (`:` command mode and `/` filter/search mode).

## Acceptance Criteria
- [x] `clifexp` launches as a native desktop window on Linux (verified on Xvfb + Mesa llvmpipe). macOS and Windows are build-verified only by the 3-OS CI matrix once the branch is pushed (deferred: this task does not push).
- [x] Worker events wake the UI via `request_repaint()` with zero idle spinning
- [x] Top tab bar supports switching/closing tabs by click and keyboard (`Ctrl+Tab`, `Alt+1..9`)
- [x] Bottom CLI bar supports `:` command entry, `/` live filter, history (`Up`/`Down`), `Esc`, and `Enter`

## Implementation Steps
- [x] Add `eframe`, `egui`, and `egui_material_icons` (embeds the Material Icons `.ttf` font directly) dependencies (after user approval) to workspace `Cargo.toml` and `crates/clifexp`
- [x] Initialize `egui_material_icons::initialize(&cc.egui_ctx)` at startup and implement `CliFExpApp: eframe::App` wiring `clifexp-core::AppState`, `WorkerPool`, and `AppEvent` drain + repaint callback
- [x] Render header toolbar, top tab bar, Places/Devices sidebar, bottom status bar, and integrated CLI bar using `egui_material_icons` glyphs with keyboard/mouse mapping

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Decisions (user-approved):** eframe 0.38.1 / egui 0.38.1 / egui_material_icons 0.10.0. eframe uses `default-features = false` with `glow` (OpenGL), `x11`, `wayland`, `clipboard`, `links`, `accesskit` and `default_fonts`; wgpu and `system_fonts` are not used.
- **Verified:**
  - `cargo test --workspace`: all green. core 71 (was 59: +4 `NavHistory`, +7 update tests for history, `Navigate`, `SelectTab`, `Action` and the ancestor cursor restore, +1 `EffectRuntime`), desktop lib 27 + bin 2, platform 42, render 5, tui 43 + 6 + 3.
  - `cargo clippy --workspace --all-targets -- -D warnings`: clean. `cargo fmt --check`: clean for clifexp, clifexp-core and clifexp-tui. The `clifexp-platform` diffs predate this task and are out of scope.
  - `scripts/check-dep-direction.sh`: ok. It now also forbids ratatui/crossterm in `clifexp` and egui/eframe/winit in `clifexp-tui`.
  - `python3 -I scripts/check-terminal-restore.py target/debug/clifexp-tui`: ALL PASS. The TUI main now uses the shared `EffectRuntime`.
  - `cargo deny check licenses bans sources`: ok, after a crate-scoped exception for `epaint_default_fonts` (OFL-1.1 + Ubuntu-font-1.0, egui's embedded text fonts). `advisories` reports RUSTSEC-2026-0706 (git2 0.21.0, `DiffBinaryFile::data`). That is pre-existing: same lockfile version as HEAD, and the platform crate never calls the diff API. CI runs advisories as non-blocking.
  - Real window on Xvfb `:99` (1400x900, llvmpipe), driven with xdotool and checked from screenshots:
    - first frame lists the repo;
    - `j`×3 moves the cursor;
    - `:` gives the COMMAND pill, typing works and the caret follows Left;
    - Enter, then `:` + Up recalls `cd src`;
    - `/ca` live-filters (`5 of 14 items`), Enter keeps the filter and Esc clears it;
    - Enter opens a directory;
    - clicking Back returns, and Forward is enabled;
    - `?` opens the Help tab (VIEWER pill);
    - `Alt+1` and `Ctrl+Tab` switch tabs, a tab click selects it, and the × button closes it;
    - clicking breadcrumb `data` navigates and clears Forward;
    - sidebar Home navigates (breadcrumb shows the Home icon, title `~`);
    - `Alt+←` from a child selects that child again;
    - `q` exits cleanly with an empty stderr.
  - Idle CPU: `/proc/<pid>/stat` utime+stime gained **0 ticks over 10 s** while idle, on every thread (main, repaint-bridge, workers).
  - `ldd target/debug/clifexp`: only libc, libm and libgcc_s. X11, Wayland, EGL/GLX and xkbcommon are dlopen'd at runtime, so the Linux CI needs no extra packages.
- **KB Consulted:** EvolusKB: none applicable. Upstream source read from the cargo registry: eframe 0.38 `App` (`logic`/`ui`/`raw_input_hook`/`on_exit`), egui 0.38 `Panel`/`Modal`/`Id::unique`, egui-winit key/text/clipboard event emission, and egui_material_icons `initialize`/icons.
- **Changes:**
  - `clifexp-core`:
    - `state/history.rs`: `NavHistory`, `NavMove`, `NAV_HISTORY_LIMIT`.
    - `ExplorerState.history`.
    - `Action::HistoryBack` / `HistoryForward` (`Alt+←` / `Alt+→`, `:back` / `:forward`).
    - `AppEvent::Action` / `Navigate` / `SelectTab`.
    - `runtime.rs`: `EffectRuntime`, the pool, handlers and cancellation that the TUI main also uses now.
  - New `crates/clifexp` (lib + bin `clifexp`):
    - `input` (egui → `KeyInput` adapter) and `bridge` (`RepaintBridge`);
    - `timers` (`next_wake`) and `view` (pure view model: mode, breadcrumbs, tab labels, status segments, CLI caret split);
    - `places` (OS user dirs → sidebar) and `theme`;
    - `ui/` with `header`, `tabbar`, `sidebar`, `status`, `cli`, `central` and the confirm modal;
    - `app` (`CliFExpApp`), `cli` (clap args, absolute start dir) and `main`.
  - Docs and config: workspace deps; `deny.toml` exception; `scripts/check-dep-direction.sh`; README (desktop build/run); specs/architecture.md §2/§3 (desktop topology, intent events, `NavHistory`, `EffectRuntime`, key adapter rules); specs/ui-layout-and-state.md (mode mapping, `Alt+←/→`, sidebar as built).
- **Deviations / deferred:**
  - The central panel is a **placeholder** virtualized name+size list, plus a basic grid for the view toggle. The real Explorer table (columns, Git badges, mouse select/double-click, wheel scroll, preview pane) is T044.
  - Document tabs show a placeholder until the DocViewer (T051). Output tabs show plain monospace lines.
  - **Disk-space bar not built:** `clifexp-platform` has no free/total-space query. It needs a new dependency (e.g. `fs4`) or a Win32/statvfs shim, and the user decides which.
  - `Recent` / `Starred` / `Trash` places are omitted until their features exist.
  - Window decorations stay native (OS title bar). The mockup's in-header minimise/maximise/close buttons are not drawn.
  - The theme follows the system light/dark setting (the mockup is light). The accent colour is #3584e4.
  - The OS close button path (`close_requested` → `Action::Quit` / `CancelClose`) is implemented but not exercised: Xvfb has no window manager to send WM_DELETE_WINDOW.
- **Next:** User review of T043. After approval: tick T043 in plans/v1.0-mvp.md, move the task to `tasks/completed/`, then activate T044 (desktop Explorer table and preview pane).

