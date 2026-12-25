# [T125] Sidebar home search and bookmarks; file menu: Open With, Cut, Copy, Move to Trash, Set as Background (desktop)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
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
- **Status:** Backlog (user request and PO decisions 2026-12-25; adr/0026 accepted; waiting for the Pencil review)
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
- [ ] Pencil pages (sidebar, entry menu, search entry and
      results) reviewed before coding
- [ ] Sidebar strip is `[☰] CliFExp [🔍]`; 🔍 and `Ctrl+Shift+F` open Search Home; results stream to the output panel as links;
      a result reveals the entry; `Ctrl+C` cancels; the 1,000-result cap holds
- [ ] Bookmarks section lists `bookmarks.toml` (missing targets dimmed with `?`), navigates on click, renames and removes;
      Add to Bookmarks works from the Folder menu and the folder entry menu
- [ ] Entry menu shows the five groups above; Open With… and Set as Background appear only where they apply
- [ ] Cut, Copy and Paste move or copy through the engine with journaling and conflict prompts; cut entries are dimmed;
      the clipboard carries the per-OS file-list formats both ways; `Ctrl+C` follows PO decision 1 (update() tests)
- [ ] Move to Trash and `Delete` trash through engine `rm`, with the `trash_fallback` rules
- [ ] Open With…, the file clipboard and Set as Background work on Linux (X11 and Wayland), Windows and macOS with no child
      process (test or lint); the clipboard crate passes `cargo deny`; `clifexp-tui` gains no dependency
- [ ] Tests: core update() tests for the clipboard, paste, trash and search actions; `entry_menu_items` per file kind;
      bookmark store parsing (shared with T092); the shortcut catalogue lists the new keys
- [ ] Real-window checks on X11 for the sidebar, menu, search and trash in a scratch folder. **Nothing touches the
      user's real clipboard, wallpaper or apps:** cut/copy/paste is checked in a separate X server (Xvfb or Xephyr, its
      own clipboard) or with the fake backend; Set as Background and Open With… use fakes. The real-OS checks (paste to and
      from another file manager, the chooser, the wallpaper) go to T062's carried list for the PO to run.
- [ ] Specs: ui-layout-and-state.md §1 (sidebar strip, Bookmarks section, entry and Folder menus, shortcuts),
      configuration.md §3, command-language.md (new `:` commands); generated docs/reference-desktop.md refreshed

## Implementation Steps
- [x] Draft adr/0026 (2026-12-25)
- [x] PO accepts adr/0026 (2026-12-25)
- [ ] Pencil pages for the sidebar, the entry menu and Search Home reviewed
- [ ] Desktop `os/` modules (open-with, file clipboard, wallpaper) behind traits with fakes; clipboard crate chosen after `cargo deny`
- [ ] Platform: bookmark store (configuration.md §3)
- [ ] Core: file clipboard state, `Cut`/`Copy`/`Paste`/`Trash`/`SearchHome` actions and `:` commands, bookmark list in state
- [ ] Desktop: sidebar strip swap, Search Home entry, Bookmarks section, entry and Folder menu items, key bindings
- [ ] Tests, real-window checks, specs, generated docs, gate

## Session Notes & Progress Ledger
_No sessions yet._
