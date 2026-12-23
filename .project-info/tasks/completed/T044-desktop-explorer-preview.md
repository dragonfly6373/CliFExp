# [T044] Desktop Explorer table and resizable Preview pane (`egui`)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase2.5-desktop
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2.5: Desktop GUI Shell)
- **Canonical KB Docs:** Upstream: docs.rs/egui, docs.rs/egui_extras (TableBuilder), docs.rs/egui_material_icons
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md §3, .project-info/specs/git-integration.md, .project-info/specs/architecture.md §2; .project-info/adr/0020-desktop-gui-egui-eframe.md
- **UI Design Reference:** .project-info/ui-design/png/1_explorer.png, .project-info/ui-design/PencilDesign.epgz
- **Depends on:** T043
- **Status:** Completed (user-approved 2026-12-23)

## Objective
Build the Desktop GUI Explorer view in `crates/clifexp` matching `.project-info/ui-design/png/1_explorer.png`: virtualized file list (`Name` with file-type color icons, filter match highlights, symlink target & Git badge; `Size` with folder item counts / human sizes; `Type` label; `Modified` relative/short date), list/grid view support, single-click select + double-click/Enter open, full keyboard navigation, live `/` filter, and optional split preview pane.

## Acceptance Criteria
- [x] Virtualized rendering handles 10,000-entry directories smoothly without UI lag
- [x] Single-click selects row and triggers debounced preview; double-click or `Enter`/`l` opens entry or enters directory
- [x] Git status badges (`M`, `U`, `S`, `!`) and branch label render accurately
- [x] Resizable preview pane displays directory, text, image, and metadata previews. Images show format, dimensions and metadata only; the thumbnail needs the T046 decode worker.

## Implementation Steps
- [x] Implement virtualized Explorer table with sortable column headers, `egui_material_icons` file-type icons, Git badges, and filter highlights
- [x] Wire mouse (click, double-click, back/parent button) and keyboard (`j`/`k`, arrows, `Enter`, `Backspace`, `.`, `r`, `~`)
- [x] Implement resizable `SidePanel::right` preview pane consuming `PreviewContent` (egui 0.38 `Panel::right` inside the central panel)

## Session Notes & Progress Ledger
### 2026-12-23 (Session 1)
- **Decisions:**
  - (user-approved) `time` 0.3.55 is now a direct dependency with `local-offset`, for the local Modified column. It was already in Cargo.lock through syntect, so no new crates were added.
  - (own call) `egui_extras` `TableBuilder` was not used. The table is drawn by hand on `ScrollArea::show_viewport`, so the crate needs no new dependency and owns its virtualization and reveal logic.
- **Verified:**
  - `cargo test --workspace`: all green.
    - core 77 (was 71). New tests cover `SelectRow` (cursor, CLI release, preview, bounds, non-Explorer tab), `OpenRow`, `SetSort`, `SetPreviewEnabled`, the child-count request, stale-drop and clear, and `CountChildrenHandler` on `MemFs` (hidden on/off, missing dir).
    - desktop lib 39 (was 27). New tests cover file kinds, the size cell, relative time with a +7 offset, column dropping, sort toggling, `reveal_offset`, highlight segments, preview meta rows, the visible range, column layout, reveal-once/centre-on-cwd and tiles per row.
    - desktop bin 2, platform 42, render 5, tui 43 + 6 + 3.
  - `cargo clippy --workspace --all-targets -- -D warnings`: clean.
  - `cargo fmt --check` (clifexp, clifexp-core, clifexp-tui): clean.
  - `scripts/check-dep-direction.sh`: ok.
  - `cargo deny check licenses bans sources`: ok.
  - `check-terminal-restore.py target/debug/clifexp-tui`: ALL PASS.
  - Real window on Xvfb `:99` (llvmpipe), driven with xdotool and checked from screenshots:
    - first frame shows the repo with folder item counts, type labels, local relative dates (+07), `M` badges on `crates/`, `Cargo.toml` and `Cargo.lock`, the branch `dev/phase2.5-desktop*` and the directory preview;
    - a click selects README.md and loads its text preview;
    - a double-click enters `crates/`, and mouse button 8 goes back with the cursor restored on `crates`;
    - clicking `Size` sorts by size ascending;
    - 10,002-entry folder: `G` jumps to the last row and scrolls it into view; `gg`; 200 wheel steps scroll without moving the cursor; 200× `j` moves the cursor to 201/10002 and it stays visible; `/0995` lists 37 of 10002 with underlined accent highlights;
    - an image shows a PNG 2300 x 1512 metadata preview;
    - the grid view renders and selects;
    - the preview toggle hides and shows the pane;
    - at 760 px wide the Type column drops and the preview auto-hides;
    - `Backspace` goes to the parent with the cursor on the child;
    - `.` shows hidden files and the `dir_a` count updates from 2 to 3 items;
    - `q` exits with an empty stderr.
  - Idle CPU: **0 ticks over 10 s** after the child counts arrived.
  - Release-style build (LTO off), 10k folder: during 3.2 s of continuous wheel scrolling the main thread used 0.82 s of CPU. That includes llvmpipe GL submission; all threads together used 17 s, which is llvmpipe rasterizing on 12 threads. 200× `j` used 0.74 s on the main thread.
- **KB Consulted:** EvolusKB: none applicable. Upstream source from the cargo registry: egui 0.38 `ScrollArea::show_viewport`/`show_rows`/`State::clamped_offset`, `Panel::show` inside a `Ui`, `Ui::make_persistent_id`, `Response::double_clicked`, the egui_material_icons glyph list, and time 0.3 `UtcOffset`/`OffsetDateTime`.
- **Changes:**
  - `clifexp-core`:
    - `AppEvent::SelectRow`, `OpenRow`, `SetSort`, `SetPreviewEnabled` and `ChildCountsLoaded`;
    - `Effect::CountChildren` and `CountChildrenHandler` (registered and cancellable in `EffectRuntime`);
    - `ExplorerState.child_counts_enabled`, `child_counts` and `child_req`, plus `request_child_counts()`.
  - `clifexp`:
    - new `explorer.rs`, the pure view model: file kinds, cells, relative time, columns, sort toggle, reveal, highlights and meta rows;
    - new `ui/explorer.rs` (virtualized table, header sort, Git badge pill, grid) and `ui/preview.rs` (preview pane);
    - `central.rs` routes to them and hosts the preview `Panel::right`;
    - `ui/mod.rs`: `UiState` gains kinds, list scroll and UTC offset, plus mouse X1/X2 history;
    - `header.rs`: preview toggle and menu checkbox;
    - `theme.rs`: file icon, colour and badge palette;
    - `status.rs`: the left segments are clipped so they no longer overlap the right ones on narrow windows (a T043 bug found while testing);
    - `app.rs` / `main.rs`: local offset and child counts enabled.
  - Workspace: `time` dependency; `clifexp` depends on `clifexp-render`.
  - Specs: architecture.md §2 (T044 intents, child counts, list scroll ownership, local offset); ui-layout-and-state.md §3 (desktop Explorer as built).
- **Deviations / deferred:**
  - Columns cannot be resized by dragging; they have fixed widths and drop responsively.
  - The text preview is not syntax-highlighted. syntect highlighting belongs to the code renderer (T053), which both the preview and DocViewer can reuse.
  - The image preview shows metadata only. A GPU thumbnail needs the T046 decode worker.
  - Folder counts use name-based hidden detection, so Windows HIDDEN-attribute children are counted.
  - In the grid view, `j`/`k` step one tile, not one tile row.
  - The `PREVIEW` mode pill stays reserved for the floating overlays (Phase 4/5). The split pane keeps `NORMAL`.
  - The disk-space bar is still pending from T043, waiting on the free-space query decision.
- **Next:** User review of T044. After approval: tick T044 in plans/v1.0-mvp.md, move the task to `tasks/completed/`, and run the Phase 2.5 exit gate. That gate needs the 3-OS CI run, which is deferred because this branch is not pushed.


### 2026-12-23 (Session 2: review)
- **Verified:**
  - `cargo test --workspace`: all green (desktop 39 + 2, core 77, platform 42, render 5, tui 43 + 6 + 3).
  - `cargo clippy --workspace --all-targets -- -D warnings`: clean.
  - `cargo fmt --all -- --check`: fails, only in `clifexp-platform` (`listing.rs`, `meta.rs`, `path.rs`, `vfs.rs`, `windows.rs`, `benches/listing.rs`). This drift predates T044; the T044 crates are clean.
  - Real window on Xvfb `:99`, on the repo and on a scratch git fixture:
    - the `M`/`S`/`U` badges and `master*` render;
    - a symlink shows its target and a broken link shows in red;
    - click-select loads the text preview, and an image shows its PNG metadata;
    - `/rea` gives 1 of 9 with the match highlighted;
    - `Enter` enters a folder and `Backspace` goes back with the cursor restored;
    - clicking the Size header twice sorts by size descending;
    - `.` shows hidden files; the grid view renders;
    - `q` exits with an empty stderr.
- **Review notes (not blocking):**
  - Clicking a row while typing a `:` command clears the typed command (`select_row` calls `cli.clear()`). Filter text survives, because it lives in `explorer.filter`.
  - Hidden entries are not dimmed in the table, though the preview pane dims them.
  - The Size column uses the shared `format_size` (`4.0K`, `341 B`), while the design uses `3.0 kB` and `255 bytes`.
  - The link type label lowercases the target label ("Link to markdown").
- **Changes:** README.md: status, a feature matrix per frontend, and the desktop mouse and keyboard table.
- **Next:** user approval to retire T044, then the Phase 2.5 exit gate (3-OS CI deferred: branch not pushed).

### 2026-12-23 (Session 3: formatting, DPI and window scaling)
- **Changes:**
  - Ran `cargo fmt` on `clifexp-platform` (whitespace only); `cargo fmt --all -- --check` now passes.
  - Fixed GUI zoom. `raw_input_hook` removed every key event, so egui's built-in `Ctrl`+`+`/`=`/`-`/`0` zoom never fired. `input::is_zoom_shortcut` now leaves these chords to egui.
  - The ☰ menu shows the zoom level with Zoom In / Zoom Out / Reset buttons (`egui::gui_zoom::zoom_menu_buttons`).
  - README and ui-layout-and-state.md §6 updated.
- **Verified:**
  - `cargo test --workspace`: 219 passed, 0 failed (desktop lib 41: new `zoom_shortcuts_are_left_for_egui` and `zoom_label_rounds_to_whole_percent`).
  - clippy `-D warnings` clean; `cargo fmt --all -- --check` clean.
  - Xvfb matrix (`-noreset`, so root properties survive), window size from `xdotool getwindowgeometry`:

    | Screen | Scale source | Window (physical px) | Logical px |
    |---|---|---|---|
    | 1366x768 | x1 | 1280x768 | clamped to the monitor |
    | 1920x1080 | `WINIT_X11_SCALE_FACTOR=1.5` | 1920x1080 | 1280x720, clamped |
    | 1920x1080 | `Xft.dpi` 144 | 1920x1080 | 1.5x |
    | 1920x1080 | `Xft.dpi` 120 | 1600x1000 | 1.25x |
    | 2560x1440 | x2 | 2560x1440 | 1280x720 |
    | 3840x2160 | x2 | 2560x1600 | 1280x800 |
    | 1280x800 | x1.5 | 1280x800 | 853x533 |

    - Text and icons are crisp at 2x.
    - At 853 logical px wide, the preview pane and the header title hide themselves.
  - Zoom: `Ctrl`+`=` ×3 enlarges the UI (the preview auto-hides as the logical width shrinks); `Ctrl`+`0` resets. A plain `-`/`=`/`+`/`0` still types into the CLI (`:a-b=c+0`). The menu shows "Zoom 110%". stderr stays empty.
- **Not covered / open:**
  - The zoom level and window size are not persisted: eframe's `persistence` feature is off and the config has no `ui.zoom`.
  - The Wayland fractional scale and a scale change when moving between monitors were not tested (Xvfb only).
  - `MIN_WINDOW` 720x480 logical is not clamped to the monitor. Above about 1.6x on a 768 px tall screen, the minimum size is taller than the screen.
- **Next:** user approval to retire T044.
