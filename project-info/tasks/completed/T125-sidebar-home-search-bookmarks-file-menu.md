# [T125] Sidebar home search and bookmarks; file menu: Open With, Cut, Copy, Move to Trash, Set as Background (desktop)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/desktop-shell-v1.1
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.5: Desktop Shell Additions)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: XDG Desktop Portal `org.freedesktop.portal.OpenURI` (`ask`
  option) and `org.freedesktop.portal.Wallpaper`, Win32 `SHOpenWithDialog` and `SystemParametersInfoW(SPI_SETDESKWALLPAPER)`,
  macOS `NSWorkspace` (`URLsForApplicationsToOpenURL`, `setDesktopImageURL`) and `NSPasteboard`, freedesktop
  `x-special/gnome-copied-files`, Win32 `CF_HDROP` + `Preferred DropEffect`, docs.rs/zbus, docs.rs/trash
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md §1 (sidebar header, Folder menu: "There is no Open With…",
  Paste and Add to Bookmarks disabled until v1.5), project-info/specs/configuration.md §3 (`bookmarks.toml`),
  project-info/specs/command-language.md (`find`, `rm`, `cp`, `mv`), project-info/specs/product-scope.md §4 (non-goals);
  project-info/adr/0017 (trash), project-info/adr/0021 (output panel), project-info/adr/0022 (GNOME Files–style shell),
  project-info/adr/0025 (no child processes for OS integration), project-info/adr/0026 (desktop OS integration; Accepted 2026-12-25)
- **UI Design Reference:** project-info/ui-design/png/1_explorer.png (sidebar), png/5_source_view_and_file_menu.png (entry menu);
  new Pencil pages for this task, reviewed by the PO before coding
- **Depends on:** T050 (output panel), T058 (output links), the v1.0.0 tag. Builds the `bookmarks.toml` store that v1.5 T092 reuses
- **Status:** Completed (2026-12-30, PO approved; Linux X11 + XFCE/portal scope verified; Windows/macOS OS backends & native Wayland MIME clipboard deferred to T127)
- **Touches:** `crates/clifexp/src/os/**` (open-with, file clipboard, wallpaper), `crates/clifexp-platform/src/**` (bookmark store), `crates/clifexp-core/src/state/**`,
  `crates/clifexp/src/ui/{sidebar,explorer,header}.rs`, `project-info/specs/**`, `project-info/adr/**`, `project-info/ui-design/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
User request (2026-12-25):
- **Sidebar:** turn the Search button into a global search of the home folder; swap the Search and Main Menu buttons; add
  bookmarks.
- **File menu** (right-click on an entry): Open With… another app, Cut and Copy with shortcut keys, Move to Trash (Delete),
  and Set as Background for images only.

Today the sidebar strip is `[🔍 Search current folder]  CliFExp  [☰]`, and the entry menu has Open, Open in New Window
(images) and Properties.

## Behaviour (PO decisions 2026-12-25, adr/0026)

### Sidebar
- Header strip becomes `[☰]  CliFExp  [🔍]`. The header bar's own Search button and `/` keep filtering the current folder.
- **🔍 Search Home** (`Ctrl+Shift+F`) opens a search entry. Typing a name and pressing `Enter` runs the engine's `find` from `~` (home only),
  case-insensitive, matching the name. Hidden folders, `.git` and `node_modules` are skipped unless `general.show_hidden` is on.
  Results stream into the output panel (adr/0021) as links (T058). `Enter` or a click on a result reveals it: navigate to the
  parent folder and focus the entry. `Ctrl+C` stops the search, like any job. At most 1,000 results, with a "more results"
  note.
- **Bookmarks** section in the sidebar, between Places and Devices, read from `bookmarks.toml` (configuration.md §3,
  per-OS targets included; this task builds the store and v1.5 T092 adds `:bookmark`/`:jump` on it). A click navigates. A bookmark whose path is missing shows dimmed with a `?`.
  Right-click offers Rename and Remove.
- **Add to Bookmarks** is enabled in the Folder menu and added to the entry menu for folders. It saves under the folder's
  name; a clash asks for another name.

### Entry menu (right-click), in this order
1. Open (`Enter`) · Open in New Window (images) · **Open With…**
2. **Cut** (`Ctrl+X`) · **Copy** (`Ctrl+C`) · Paste (`Ctrl+V`, in the Folder menu, now enabled)
3. **Move to Trash** (`Delete`)
4. **Set as Background** (images only)
5. Properties (`Alt+Enter`)

- **Open With…** shows the system's own app chooser:
  - Linux: the portal `OpenURI` with `ask: true` over D-Bus.
  - Windows: `SHOpenWithDialog`.
  - macOS: has no system chooser, so a submenu lists the apps from `URLsForApplicationsToOpenURL`.
  - No shell and no child process (adr/0025 rule).
- **Cut / Copy / Paste:**
  - Cut and Copy put the focused entry (the selection once T070 lands) on the **OS clipboard as a file list**, so other
    apps can paste it (adr/0026 §2): Linux `text/uri-list` + `x-special/gnome-copied-files`, Windows `CF_HDROP` +
    `Preferred DropEffect`, macOS `NSPasteboard` file URLs. A cut entry is drawn dimmed.
  - Paste reads the OS clipboard's file list, so files copied in another file manager paste too. It runs engine `cp` or
    `mv` into the current folder. These are journaled, so v1.5 `:undo` covers them, and conflicts use the engine's
    existing prompts. A pasted cut clears the clipboard.
  - `Ctrl+C` copies only while the file list is focused and no job runs; with a job running it cancels; `Esc` clears
    messages.
  - The status bar shows `2 items copied` / `cut`.
- **Move to Trash** runs engine `rm` on the focused entry, which trashes and keeps the `trash_fallback` rules (adr/0017).
  `Shift+Delete` is not bound: permanent delete stays a typed `rm -f`.
- **Set as Background** sets the desktop wallpaper:
  - Linux: the portal `Wallpaper`.
  - Windows: `SystemParametersInfoW`.
  - macOS: `NSWorkspace`.
  - Windows and macOS ask first (`Set sample.png as the desktop background? (y/n)`); on Linux the portal shows its own preview.
  - A failure goes to the status bar. Only image formats the OS accepts are offered (png, jpg, bmp, webp where supported).
- The TUI is unchanged. The core actions (cut, copy, paste, trash, home search) get `:` commands so a later TUI task can
  bind them.

## PO decisions (2026-12-25)
1. `Ctrl+C` copies in the focused file list when no job runs; a running job is still cancelled; `Esc` clears messages.
2. Files are shared with other apps through the OS clipboard, in both directions.
3. Open With… and Set as Background are recorded in adr/0026, accepted as written on 2026-12-25.
4. Search Home searches `~` only; shortcut `Ctrl+Shift+F`.
5. Ships in the new v1.1 release (plans/v1.1-desktop-shell.md), after v1.0.0.

## Acceptance Criteria
- [x] PO confirms the behaviour and the open decisions (2026-12-25)
- [x] adr/0026 accepted (2026-12-25)
- [x] Pencil pages (sidebar, entry menu, search entry and
      results) reviewed before coding (approved 2026-12-29; PencilDesign re-indexed 1–10; PO decision: side preview pane displays plain text only without formatting)
- [x] Sidebar strip is `[☰] CliFExp [🔍]`; 🔍 and `Ctrl+Shift+F` open Search Home; results stream to the output panel as links;
      a result reveals the entry; `Ctrl+C` cancels; the 1,000-result cap holds
- [x] Bookmarks section lists `bookmarks.toml` (missing targets dimmed with `?`), navigates on click, renames and removes;
      Add to Bookmarks works from the Folder menu and the folder entry menu
- [x] Entry menu shows the five groups above; Open With… and Set as Background appear only where they apply
- [x] Cut, Copy and Paste move or copy through the engine with journaling and conflict prompts; cut entries are dimmed;
      the clipboard carries the per-OS file-list formats both ways; `Ctrl+C` follows PO decision 1 (update() tests)
- [x] Move to Trash and `Delete` trash through engine `rm`, with the `trash_fallback` rules
- [x] Open With…, the file clipboard and Set as Background work on Linux (X11 + XFCE/portal verified; native Wayland MIME file clipboard and Windows/macOS OS backends deferred to T127) with no child
      process (test or lint); the clipboard crate passes `cargo deny`; `clifexp-tui` gains no dependency
- [x] Tests: core update() tests for the clipboard, paste, trash and search actions; `entry_menu_items` per file kind;
      bookmark store parsing (shared with T092); the shortcut catalogue lists the new keys
- [x] Real-window checks on X11 for the sidebar, menu, search and trash in a scratch folder. **Nothing touches the
      user's real clipboard, wallpaper or apps:** cut/copy/paste is checked in a separate X server (Xvfb or Xephyr, its
      own clipboard) or with the fake backend; Set as Background and Open With… use fakes. The real-OS checks (paste to and
      from another file manager, the chooser, the wallpaper) go to T062's carried list for the PO to run.
- [x] Specs: ui-layout-and-state.md §1 (sidebar strip, Bookmarks section, entry and Folder menus, shortcuts),
      configuration.md §3, command-language.md (new `:` commands); generated docs/reference-desktop.md refreshed

## Implementation Steps
- [x] Draft adr/0026 (2026-12-25)
- [x] PO accepts adr/0026 (2026-12-25)
- [x] Pencil pages for the sidebar, the entry menu and Search Home reviewed (2026-12-29)
- [x] Desktop `os/` modules (open-with, file clipboard, wallpaper) behind traits with fakes; clipboard crate chosen after `cargo deny`
- [x] Platform: bookmark store (configuration.md §3)
- [x] Core: file clipboard state, `Cut`/`Copy`/`Paste`/`Trash`/`SearchHome` actions and `:` commands, bookmark list in state
- [x] Desktop: sidebar strip swap, Search Home entry, Bookmarks section, entry and Folder menu items, key bindings
- [x] Tests, real-window checks, specs, generated docs, gate (verified 2026-12-30; PO approved)

## Session Notes & Progress Ledger
### 2026-12-29 — Antigravity Agent (Session 1, paused at user request)
- **Completed prior milestone:** Closed `T065` (`009f26f`), ticked v1.0 gate in `v1.0-mvp.md` and `00-master-roadmap.md`, retired `T065` to `completed/`, and created local tag `v1.0.0` (Linux-only; `T127` deferred).
- **UI Design (PencilDesign.epgz):** Created and approved v1.1 screens; updated master `1 · Explorer` with v1.1 sidebar (`[☰] CliFExp [🔍]`, Places, Bookmarks, Devices); dropped 2 outdated formatted-preview/old-menu pages; re-indexed document cleanly `1`–`10`; recorded PO decision that Explorer side preview pane shows plain text only (unformatted), while formatted/Page view lives in Document Windows.
- **T125 Changes saved in working tree (uncommitted):**
  - `crates/clifexp-platform/src/bookmarks.rs`, `dirs.rs`, `lib.rs`: `BookmarkStore` (`bookmarks.toml`, plain & per-OS targets, `~` expansion, atomic save, name validation, unit tests).
  - `crates/clifexp-core/src/state/{types,mod,keymap,shortcuts,ui_commands,output_panel,update}.rs`, `event.rs`, `runtime.rs`, `snapshots/clifexp_core__state__help__tests__help_terminal_markdown.snap`: `FileClipboard`, `FileClipboardOp`, `SearchHomeHandler` (VirtualFs, skips hidden/`.git`/`node_modules`, 1,000-result cap, streaming `OutputLink`s + reveal-on-open), `Ctrl+C` dual semantics (cancel running job vs copy focused entry in Explorer), `Esc` message clear, `Ctrl+X`/`Ctrl+V`/`Delete` Explorer actions, `:cut`/`:copy`/`:paste`/`:trash`/`:search-home`, Desktop shortcut catalogue rows, `ConfirmWallpaper`, and core `update()` unit tests.
  - `Cargo.toml`, `crates/clifexp/Cargo.toml`, `crates/clifexp/src/lib.rs`: exposed already-locked `arboard` (`3.7.0`) and Linux `zbus` (`5.19.0`, `blocking-api`) for desktop crate only (`clifexp-tui` unchanged); declared `pub mod os;` in `crates/clifexp/src/lib.rs` (module files not yet created).
- **Next (on resume):**
  1. Create `crates/clifexp/src/os/{mod,clipboard,open_with,wallpaper}.rs` (traits + fakes + Linux XDG Portal `OpenURI`/`Wallpaper` via `zbus`, X11/Wayland bidirectional file clipboard via `x11rb`/`arboard`, zero child processes, static no-`Command` test).
  2. Wire Desktop UI: `crates/clifexp/src/{app,input,shell}.rs` and `crates/clifexp/src/ui/{mod,sidebar,explorer,header,dialogs}.rs` (swapped sidebar strip, inline Search Home input, Bookmarks section with Rename/Remove & missing `?`, 5-group entry context menu, dimmed cut entries, Folder menu Paste & Add to Bookmarks, `Ctrl+Shift+F` shortcut, background OS service calls).
  3. Update specs (`ui-layout-and-state.md`, `configuration.md`, `command-language.md`, `product-scope.md`) and generated `docs/reference-desktop.md`; ask user to run verification gate (`cargo fmt`, `cargo clippy`, `cargo test`, `cargo deny`), then commit `T125` and move to `T128` (`hayro` spike gate).

### 2026-12-30 — Antigravity Agent (Session 2)
- **Changes:**
  - `crates/clifexp/src/os/{mod,open_with,wallpaper,clipboard}.rs`: Implemented `OsServices` with trait abstractions and fakes (`FakeOpenWith`, `FakeWallpaper`, `FakeFileClipboard`), Linux XDG Desktop Portal `OpenURI.OpenFile` (`ask: true`) and `Wallpaper.SetWallpaperFile` (`show-preview: true`, `set-on: background`) over `zbus::blocking`, bidirectional X11 file clipboard via dedicated `x11rb` selection-owner thread (`x-special/gnome-copied-files`, `text/uri-list`, `text/plain`/`UTF8_STRING`) + `arboard` fallback, supported-wallpaper format filtering, unit tests, and static no-child-process test.
  - `crates/clifexp/src/input.rs`, `shell.rs`: Added `ShellShortcut::SearchHome` (`Ctrl+Shift+F`), enabled `Add to Bookmarks` and `Paste` (`Ctrl+V`, current folder only) in `folder_menu`.
  - `crates/clifexp/src/ui/{mod,sidebar,explorer,header,dialogs}.rs`: Swapped sidebar header strip to `[☰] CliFExp [🔍]`, added inline Search Home input, added Bookmarks section between Places and Devices (dimmed `?` for missing targets, right-click Rename/Remove), added Bookmark add-on-clash / rename modal dialog, dimmed cut entries in Explorer list & grid, implemented 5-group entry context menu (`Open`, `Open in New Window`, `Open With…` | `Cut`, `Copy` | `Move to Trash` | `Set as Background` / `Add to Bookmarks` | `Properties`) with disabled portal tooltips and unit tests, wired Folder menu `Add to Bookmarks` & `Paste`.
  - `crates/clifexp/src/app.rs`: Wired `OsServices`, background portal availability probe, `bookmarks.toml` load/atomic CRUD, `Effect::SetWallpaper`, `pending_file_clipboard` write/clear, `pending_paste_request` OS read, and `DesktopRequest` handling off the UI thread.
  - `project-info/specs/{ui-layout-and-state,configuration,command-language,product-scope}.md`, `docs/reference-desktop.md`: Updated specs and desktop reference docs.
- **Verified:** Code review for clippy/no-comments/no-unsafe/no-child-process rules; tests not executed (user-run per global rule).
- **Next:** User runs fmt/clippy/test/docs/deny gate and X11 scratch-folder checks; once green and approved, commit `T125`, retire to `completed/`, and proceed to `T128`.

### 2026-12-30 — Antigravity Agent (Session 3 — verification & blocking fixes)
- **Changes:**
  - `docs/reference-terminal.md`: Added `:cut`, `:copy`, `:paste`, `:trash`, `:search-home` so `reference_docs` test passes.
  - `crates/clifexp-core/src/event.rs`, `runtime.rs`, `state/output_panel.rs`, `state/update.rs`: Fixed `SearchHomeHandler` to resolve directories via `self.vfs.resolve(&dir)` and skip symlinks/`entry.is_hidden`; added dedicated `search_home_cancel` slot in `EffectRuntime` (cancels superseded searches and `CancelCommands`); switched Search Home command header to `:search-home <query>` so output-panel Re-run re-executes Search Home; added `update_search_results` preserving cursor/scroll/focus during streaming and explicit cancelled status; fixed `trash_selected` to pass `rm -r --` for directories (`rm --` for files) and `cp -r --`/`mv --` in `paste_files`; added `AppEvent::FileClipboardCleared`.
  - `crates/clifexp/src/os/{mod,clipboard,wallpaper}.rs`, `app.rs`, `ui/{sidebar,explorer,mod}.rs`, `input.rs`: Wired X11 `SelectionClear` callback -> `AppEvent::FileClipboardCleared` to clear cut dimming when external apps take clipboard ownership; fixed frame-1 focus drop in `search_home_input`; fixed `is_dir_like(entry.kind)` and clippy pedantic lints; gated `PORTAL_MISSING_HINT` import in `wallpaper.rs` for non-Linux targets; added unmatched `Key::V` release fallback in `KeyTranslator` so `Ctrl+V` pastes from external X11 clipboards that offer only `text/uri-list` / `x-special/gnome-copied-files` (where `egui-winit` swallows `Key::V` press when no text target is present).
- **Verified:**
  - `cargo fmt --all -- --check`: green.
  - `cargo clippy --workspace --all-targets -- -D warnings`: green (0 warnings).
  - `cargo test --workspace`: all workspace unit, integration, snapshot, and reference-doc tests green (`0 failed`).
  - `./scripts/check-dep-direction.sh` & `python3 scripts/check-links.py`: green.
  - `cargo deny check licenses bans sources`: green (`bans ok, licenses ok, sources ok`; advisory DB fetch needs network outside sandbox).
  - Isolated `Xvfb :99` + `openbox` real-window checks in scratch folder (zero touch to user clipboard/wallpaper/home/D-Bus): verified sidebar `[☰] CliFExp [🔍]` + `docs` & dimmed `gone ?` bookmarks, 5-group PNG entry menu (with disabled portal items) and folder entry menu (`Add to Bookmarks`), directory & file trashing via `Delete`, `Ctrl+C`/`Ctrl+X` serving `x-special/gnome-copied-files` + `text/uri-list` + `UTF8_STRING`, cut dimming & automatic un-dimming on external `SelectionClear`, `Ctrl+V` pasting `notes.md` from external `xclip -t text/uri-list` into `dest_dir`, and `Ctrl+Shift+F` Search Home skipping hidden/`node_modules` and revealing `docs/architecture_plan.md` on `Enter`.
  - Real-desktop Linux/XFCE checks (PO, 2026-12-30): `Open With…` (XDG Portal `OpenURI`) — DONE; `Set as Background` on PNG/JPG/BMP/WebP (pure-D-Bus `org.xfce.Xfconf` fallback with confirmation prompt) — DONE.
- **Closed (2026-12-30):** PO confirmed `T125` close; moved to `project-info/tasks/completed/` and committed on branch `dev/desktop-shell-v1.1`. Windows/macOS OS backends and native Wayland MIME file clipboard recorded in `T127`.
