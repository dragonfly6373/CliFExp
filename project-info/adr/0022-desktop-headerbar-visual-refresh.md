# ADR 0022: Desktop visual language follows a GNOME Files–style header bar and adaptive list

- **Status:** Accepted (2026-12-24, T066 started; `ui.client_decorations` ships with the proposed default `false`, which the PO still has to confirm)
- **Date:** 2026-12-23
- **Amends:** adr/0020 (desktop shell layout). `ui-layout-and-state.md` §1 and §3 (desktop) are updated with T066/T067.
- **Supersedes as the visual reference:** `ui-design/png/1_explorer.png` for the header, sidebar and Explorer list. The bottom CLI bar
  and status bar keep their current design. The image modal and document preview designs (`2_`–`4_*.png`) are unchanged.

## Context
The product owner shared a GNOME Files (Nautilus 46+, libadwaita) screenshot on 2026-12-23 and asked for the desktop UI to look
like it. The as-built shell (T043/T044) uses a VS Code–style layout: back/forward arrows in the sidebar's top strip, separate
breadcrumb chips, five toolbar buttons, a striped 28 px table with column dividers, and the `/` filter in the bottom CLI bar.

The reference shows:
- **Sidebar header:** search button, app title and a ☰ menu at the top of the sidebar. Rounded pill rows (Home, Recent, Starred,
  Network, Trash, then user folders), with no section titles.
- **Header bar:** back/forward, then one rounded **location pill** with `/`-separated segments. Leading segments scroll off to the
  left under a fade, and middle segments are elided inside the name (`che… tor`). The current folder is bold. A `⋮` button sits
  at the right end of the pill.
- **Folder menu (popover from `⋮`):** New Folder… (Shift+Ctrl+N), Open With…, Open in Console, Reload (F5),
  Add to Bookmarks (Ctrl+D), Copy Location, Paste, Select All, Properties (Alt+Return). Shortcut hints are right-aligned and
  sections are separated.
- **Right side of the header:** search-in-folder button, a view split button (grid/list icon plus a ▾ dropdown) and a window close `×`
  (client-side decorations).
- **Search entry:** a centred rounded entry under the header with the query and a clear `×`.
- **App menu (☰ in the sidebar header):** New Window, New Tab, Undo/Redo, Preferences, Keyboard Shortcuts (Ctrl+?), Help (F1),
  About.
- **Keyboard Shortcuts dialog** (second set of screenshots, 2026-12-23): a centred rounded card titled "Shortcuts", with a search
  button on the left and a round close `×` on the right. Sections sit in two columns (Navigation/Editing, View/Tabs,
  General/Opening). Each row is keycaps (`Ctrl` `+` `L`, alternatives split by `/`, ranges as `0 ⋯ 8`) plus a description, and
  the keyboard-focused row gets an accent ring. Numbered round page buttons (1 2 3) sit at the bottom.
- **List:** about 52 px rows, about 32 px coloured file icons, no stripes or column dividers, and a rounded inset hover/selection
  fill. Only the sorted column shows a caret. SI sizes (`11.9 kB`) and friendly dates (`Today, 4:46 PM`, `Last week`).

## Decision
1. **Header bar (T066):** back/forward move from the sidebar strip into the header, left of the location pill. The pill replaces
   the breadcrumb chips. Clicking empty space in the pill, or pressing `Ctrl+L`, turns it into an editable path entry that reuses
   the T041 path completion. `Enter` navigates through the existing `Navigate` intent, and `Esc` cancels.
2. **Folder menu (T066):** `⋮` in the pill (and a right-click on a segment, for that folder) opens a popover menu. Every item maps to
   an existing intent or builtin, and nothing spawns a process (charter):
   - New Folder… runs `mkdir` through the engine (`RunCommand`), so it is journalled like a typed command.
   - Open in Console focuses the integrated CLI bar in `:` mode. This app's console *is* the CLI bar.
   - Reload is `Action::Reload`. Copy Location copies the cwd with `egui::Context::copy_text`.
   - Properties shows the folder in the preview pane until a properties dialog exists.
   - Add to Bookmarks (T092), Paste (T093) and Select All (T070) are listed **disabled** with a "coming in v1.5" hint.
     `Ctrl+D` stays half-page down in the Explorer (ui §6), so bookmarks get a different chord when T092 lands.
   - Open With… is **left out**: it needs an OS app chooser and process spawning (a new ADR if ever wanted).
3. **Sidebar (T066):** the top strip holds a search button (it opens the folder search entry; a recursive search stays out of scope),
   the app title and the ☰ app menu, which moves out of the header. The menu holds: a zoom row (− 100% +); Undo/Redo, disabled until
   T076 (v1.5); Preferences, disabled until T059; Keyboard Shortcuts (`Ctrl+?`, T068); Help (`?`); About CliFExp (version,
   license, repository); Quit (`q`). New Window and New Tab are left out: there is one window, and the Explorer is the only browsing
   tab (ui §4). Rows become
   rounded pills. The as-built rule stays: only places backed by a real directory or a shipped feature are listed. `F9` and a
   header toggle hide the sidebar, and it auto-hides below 640 logical px.
4. **View controls (T066):** a split button replaces the list/grid/preview buttons. The left half toggles list/grid. The ▾ menu has
   List/Grid, Show Hidden Files, Sort by (Name/Size/Type/Modified, Reversed) and Preview Pane.
5. **Folder search entry (T066):** on desktop, `/` and the search buttons show the centred search entry under the header
   instead of typing into the CLI bar. The core state does not change: it is still `Focus::Cli(Filter)` and `explorer.filter`. So
   `update()`, the TUI and the status `COMMAND` pill keep working. `Esc` clears and hides the entry. `Enter` keeps the filter and
   returns focus to the list, and the entry stays visible while a filter is applied.
6. **Window controls (T066, PO to confirm the default):** `ui.client_decorations` (`false` by default) turns off OS decorations. The
   header then becomes the drag area (double-click maximises), and minimise/maximise/close are drawn at its right end. Resizing uses
   `ViewportCommand::BeginResize` from the window edges.
7. **Explorer list (T067):** `ui.density = "comfortable" | "compact"`. Comfortable (the default, as in the reference) uses 48 px rows
   and 30 px icons. Compact keeps today's 28 px rows for big folders. No stripes and no column dividers. The rounded 8 px
   hover/selection fill is inset 8 px from the list edges, and the cursor row uses a neutral selected fill with an accent focus ring
   while the list has keyboard focus. Only the sorted column header shows its caret. Desktop sizes use SI units (`255 bytes`,
   `11.9 kB`, `3.1 MB`); the TUI keeps `format_size`. Dates read `Today, HH:MM`, `Yesterday, HH:MM`, a weekday (2–6 days),
   `Last week` (7–13 days), then `18 Dec 2026`; the tooltip keeps the full timestamp. Hidden entries are dimmed.
8. **Theme tokens (T066):** `theme.rs` gains named surface colours and radii for both a dark and a light palette:
   - window, sidebar, view, header and popover surfaces;
   - hover, selected and focus-ring fills;
   - radii 6 (buttons), 8 (rows/pills), 12 (popovers).

   The palette follows the OS theme through egui's `ThemePreference::System`. Icons stay `egui_material_icons` (adr/0020): coloured
   Material glyphs, not raster icon themes.
9. **Keyboard shortcuts stay as they are (PO decision 2026-12-23):**
   - Every binding in `clifexp-core` `keymap.rs` and ui-layout-and-state.md §6 keeps its key and meaning.
   - The GNOME Files defaults in the reference are **not** adopted: `Ctrl+H` hidden, `Alt+↑` parent, `Ctrl+PgUp`/`PgDn` tabs,
     `Ctrl+1`/`Ctrl+2` view (`Ctrl+1` is already tab 1), `F2`, `Delete`, `Ctrl+W`, `Ctrl+F` and `Ctrl+D` bookmark (`Ctrl+D` is
     half-page down).
   - New chords are added only for new actions with no binding today: `Ctrl+L` edit location, `F9` sidebar, `Shift+Ctrl+N` new
     folder, `Alt+Return` properties and `Ctrl+?` shortcuts dialog.
   - A unit test checks that none of the new chords collides with an existing binding in any `KeyContext`, and that the
     CLI-focused text input still receives plain characters.
   - Menus and tooltips show the existing keys (`r`/`F5` Reload, `:` Open in Console, `.` Hidden Files, `?` Help).
10. **Keyboard Shortcuts dialog (T068):** a modal card (dimmed backdrop) in the style of the reference, filled from the live keymap
    so it never drifts:
    - A shared `clifexp-core` shortcut catalogue groups the `keymap.rs` tables (single keys and chords) by section and labels each
      action. It also shows the action's CLI equivalent (`Action::cli_command`, FR-1.4) as weak text, since that is this app's
      differentiator.
    - Desktop-only keys (zoom, the T066 additions) and CLI editing keys (T014) are added as catalogue extras.
    - Sections: Navigation, Command Line, View, Tabs, Image Viewer, Document, General. Pages are laid out automatically (two
      columns, one when the window is narrow) with numbered page buttons.
    - Search (the button, or start typing) filters across all pages by description, key or command. Arrow keys and `Tab` move the
      focus ring; `←`/`→` and `PgUp`/`PgDn` change page; `Esc` clears the search, then closes.
    - Keycaps are drawn as rounded chips. Arrows and Return use Material glyphs, because egui's default fonts have no arrow glyphs.
    - The same catalogue feeds the T057 Help tab's keymap section, so the TUI shows the same list.
11. **Unchanged:** the tab bar, CLI bar, status bar, preview pane, image modal and document viewer keep their behaviour and get the new
   tokens. The tab bar hides while only the Explorer tab is open (`ui.tab_bar = "auto" | "always"`, default `auto`).

## Alternatives Considered
- **Copy GTK/libadwaita directly through gtk-rs:** rejected. It adds C GTK dependencies and breaks the pure-Rust, three-OS charter
  (adr/0011, adr/0020).
- **Keep the T043 layout and only restyle colours:** rejected. The PO asked for the header-bar structure (location pill, folder menu,
  search entry), not only for colours.
- **Move the `/` filter UI into core state:** not needed. The search entry renders the existing `Focus::Cli(Filter)` state, so the
  TUI and the `update()` tests stay as they are.

## Consequences
- The desktop renderer changes (`ui/header.rs`, `ui/sidebar.rs`, `ui/explorer.rs`, `ui/cli.rs`, `theme.rs`, `view.rs`), plus small
  intents: `NewFolder` through `RunCommand mkdir`, `CopyLocation` (UI-only) and `ToggleSidebar` (UI-only).
- T068 adds the shortcut catalogue to `clifexp-core` and the dialog to `clifexp`. T057 renders the same catalogue as a StyledDoc.
- New config keys in `configuration.md`: `ui.density`, `ui.client_decorations`, `ui.tab_bar`.
- `clifexp-platform` gains a UI-agnostic `format_size_si` next to `format_size`.
- Phase 4/5 overlays (T047, T051) and the T050 output panel are built on the new tokens, so Phase 2.6 is scheduled before them.
- `1_explorer.png` is kept for history. `PencilDesign.epgz` should be re-exported to the new look when the PO updates it.
