# [T066] Desktop header bar, location pill, folder menu, sidebar and search entry (GNOME Files–style)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 2.6: Desktop UI Refresh)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: egui 0.38 `Popup`/`menu_button`, `Context::copy_text`, `ViewportCommand::{StartDrag, BeginResize, Close, Minimized, Maximized}`, `ThemePreference::System`; egui `custom_window_frame` example; GNOME HIG header bars and path bars (visual reference only)
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md §1, §2, §6; project-info/specs/configuration.md; project-info/adr/0020-desktop-gui-egui-eframe.md, project-info/adr/0022-desktop-headerbar-visual-refresh.md (proposed)
- **UI Design Reference:** the PO's GNOME Files screenshot (2026-12-23, described in adr/0022 §Context). It is not stored in the repo because it shows private file names.
- **Depends on:** T043, T044, T041 (path completion reused by the editable location entry)
- **Status:** Backlog (added at the user's request, 2026-12-23)
- **Touches:** `crates/clifexp/src/**`, `crates/clifexp-core/src/event.rs`, `crates/clifexp-core/src/state/**`, `crates/clifexp-platform/src/config.rs`, `project-info/specs/ui-layout-and-state.md`, `project-info/specs/configuration.md`, `project-info/adr/0022-desktop-headerbar-visual-refresh.md`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Restyle the desktop shell (`crates/clifexp`) to the GNOME Files–style structure in adr/0022:
- a sidebar header with search, title and the ☰ app menu;
- back/forward and a single rounded location pill with a `⋮` folder menu;
- a view split button;
- a centred folder search entry for `/`;
- shared dark/light theme tokens.

`clifexp-core` state and the TUI stay unchanged, apart from small intents.

## Acceptance Criteria
- [ ] Theme tokens in `theme.rs` (surfaces, hover/selected/focus fills, radii 6/8/12) for dark and light. The palette follows the OS theme (`ThemePreference::System`). Every shell widget uses the tokens; no stray hex colours are left in `ui/`
- [ ] Sidebar header strip (header height): search button, `CliFExp` title, ☰ app menu. Menu items in order: zoom row (− 100% +); Undo / Redo disabled (v1.5, T076); Preferences disabled until T059; Keyboard Shortcuts `Ctrl+?` (opens the T068 dialog, or is disabled until T068 lands); Help `?`; About CliFExp (version, license, repository); Quit `q`. Rows are rounded pills. `F9` and a header toggle hide the sidebar, and it auto-hides below 640 logical px
- [ ] Header bar: back/forward, then the location pill:
  - `/`-separated segments, Home shown as a home icon plus "Home" when under `~`, current segment bold;
  - when space runs out, leading segments scroll off under a left fade and long middle names are elided in the middle (`che…tor`);
  - clicking a segment navigates; a right-click opens the folder menu for that segment
- [ ] Editable location: clicking empty pill space or `Ctrl+L` swaps in a text entry with the cwd selected and T041 path completion. `Enter` navigates, an invalid path shows the error message, and `Esc` restores the pill
- [ ] Folder menu (`⋮`, a popover with right-aligned shortcut hints and separators):
  - New Folder… (`Shift+Ctrl+N`, inline name prompt → `mkdir` via `RunCommand`);
  - Open in Console (`:`, focuses the CLI bar in command mode);
  - Reload (`r` / `F5`);
  - Copy Location (copies the cwd);
  - Properties (`Alt+Return`, shows the folder in the preview pane);
  - Add to Bookmarks, Paste and Select All shown disabled with a "v1.5" hint. No Open With…
- [ ] View split button: the left half toggles list/grid. The ▾ menu has List/Grid, Show Hidden Files, Sort by (Name/Size/Type/Modified + Reversed) and Preview Pane. It replaces the three toolbar buttons and the old header ☰
- [ ] Folder search entry: `/` and both search buttons show a centred rounded entry (max 480 px) under the header, bound to `Focus::Cli(Filter)` and `explorer.filter`, with a clear `×`:
  - `Esc` clears and hides it;
  - `Enter` keeps the filter, focuses the list, and leaves the entry visible while a filter is applied;
  - the bottom CLI bar no longer shows the `/` prompt on desktop
- [ ] Tab bar hides while only the Explorer tab is open (`ui.tab_bar = "auto" | "always"`, default `auto`)
- [ ] `ui.client_decorations` (PO confirms the default; proposed `false`): when on, the header is the drag area (double-click maximises), minimise/maximise/close are drawn at its right end, and edges resize through `BeginResize`
- [ ] Current keyboard shortcuts unchanged (adr/0022 §9): every existing binding behaves as before. The only additions are `Ctrl+L`, `F9`, `Shift+Ctrl+N` and `Alt+Return`. A test asserts that no addition collides with a binding in any `KeyContext`, and that CLI text input still receives plain characters
- [ ] Pure view-model unit tests: segment layout and elision for given widths, middle-elide of names, menu item enable/disable, the location entry's parse and error path, and the search-entry visibility rules. `update()` tests for the new intents (`NewFolder` → `RunCommand mkdir`)
- [ ] Verified in a real window (dark and light, 1x and 2x, narrow and wide) with screenshots in the session notes. TUI tests and `check-terminal-restore.py` still pass

## Implementation Steps
- [ ] Accept adr/0022. Update ui-layout-and-state.md §1/§2/§6 and configuration.md (`ui.tab_bar`, `ui.client_decorations`)
- [ ] `theme.rs`: token structs for dark/light, applied in `apply_style`, with `ThemePreference::System`
- [ ] `view.rs`: pure location-pill model (segments, measured widths → visible range + elisions) with tests
- [ ] `ui/header.rs`: rewrite as nav + location pill + editable entry + folder popover + view split button (+ window controls)
- [ ] `ui/sidebar.rs`: header strip and pill rows; sidebar toggle and auto-hide
- [ ] `ui/search.rs` (new): centred search entry. `ui/cli.rs` drops the `/` rendering on desktop; `input.rs` maps the new chords `Ctrl+L`, `F9`, `Shift+Ctrl+N` and `Alt+Return` (no existing binding changes)
- [ ] Core: `NewFolder(name)` intent → `RunCommand` for `mkdir` (engine path, journalled); UI-only state for sidebar and location editing
- [ ] Window decorations behind config
- [ ] Tests, clippy, fmt, real-window screenshots

## Notes
- Screenshots on this machine (GNOME Wayland, no Xvfb/xdotool): run the app with `env -u WAYLAND_DISPLAY` to force XWayland, find the window with `xprop -root _NET_CLIENT_LIST` + `xprop -id <id> WM_NAME`, then `import -window <id> out.png`.
- `Ctrl+D` is half-page down in the Explorer (ui §6), so the disabled Add to Bookmarks item shows no `Ctrl+D` hint.

## Session Notes & Progress Ledger
_No sessions yet._
