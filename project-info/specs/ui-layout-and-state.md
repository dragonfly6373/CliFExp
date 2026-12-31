# Spec: UI Layout, Modes & Keymap

- **Status:** Living — Desktop UI visual source: `project-info/ui-design/` (`PencilDesign.epgz`, `png/1_explorer.png`–`7_document_window_source_view_and_menu.png`, `prototype/index.html`); TUI source: `input/wireframe.md` §1–4
- **ADRs:** 0004 (state machine), 0006 (output routing), 0020 (Desktop GUI `egui`/`eframe` + `clifexp-tui`), 0008 (TUI images), 0022 (GNOME Files–style desktop refresh), 0026 (desktop OS integration)

## 1. Screen Layout

### Desktop GUI (`clifexp`, `eframe`/`egui` — ref: `project-info/ui-design/png/1_explorer.png`–`7_document_window_source_view_and_menu.png`)
Native OS window with docked panels in the GNOME Files style of adr/0022 (T066): a full-height sidebar
with its own header strip on the left, a full-width status bar at the bottom, and the header bar, search
entry, tab bar, main viewport and command panel stacked to the right of the sidebar.

```
┌──────────────────┬──────────────────────────────────────────────────────────┐
│ [☰] CliFExp [🔍] │ [←][→] ( / data / projects / app            [⋮] ) [🔍][▤|▾] │  header bar
│                  ├──────────────────────────────────────────────────────────┤
│  Home            │               ( 🔍 Search current folder      × )        │  search entry (only while filtering)
│  Desktop         ├──────────────────────────────────────────────────────────┤
│  Documents       │ ~/projects/app | README.md x | ...         Ctrl+Tab      │  tab bar (only with 2+ tabs)
│  ...             ├──────────────────────────────────────────────────────────┤
│ ──────────────── │ Name            Size      Type        Modified           │  main viewport
│  Bookmarks       │ src             12 items  Folder      Today              │  (+ right preview pane)
│ ──────────────── ├──────────────────────────────────────────────────────────┤
│  Filesystem      │ : cp README.md ~/projects/...          : focus · ? help  │  command panel (grows upward)
├──────────────────┴──────────────────────────────────────────────────────────┤
│ NORMAL  14 items · 1 selected          Sort: Name asc · Tab 1/4 · Item 7/14 │  status bar (full width)
└─────────────────────────────────────────────────────────────────────────────┘
```

Panel order in `ui::draw` decides which bar spans what: status bar → sidebar (when visible) → header bar → search entry (when
visible) → tab bar (when visible) → command panel (height computed before the panel from the wrapped command text) → central
panel. Overlays (image modal, confirm, New Folder, About) are drawn after the central panel. With `ui.client_decorations` the
window edges resize through `BeginResize` and are checked last.

The PNG exports in `ui-design/png/` predate this shell layout. adr/0022 supersedes `1_explorer.png` for the header, sidebar and
list; `PencilDesign.epgz` is still the source for the image modal and document preview.

Theme tokens live in `crates/clifexp/src/theme.rs` (`Palette::DARK`/`LIGHT`, radii 6/8/12, `viewer::*` for the image modal). The
palette follows `[ui] appearance` (system = the OS theme, or dark / light, T124); `CLIFEXP_THEME=dark|light` overrides it
(configuration.md §1). Pure view models for the shell are
in `crates/clifexp/src/shell.rs`.

| Region | Panel | Content |
|---|---|---|
| Header bar | `Panel::top` (right of the sidebar) | A sidebar toggle while the sidebar is hidden, Back/Forward (`←` `→`), the **location pill**, the Search button and the **view split button**. With `ui.client_decorations = true` the whole bar is the window drag area (double-click maximises / restores) and minimise / maximise / close are drawn at its right end; otherwise the OS draws the title bar. The window title stays `<folder> — clifexp`. |
| Location pill | inside the header bar | `/`-separated segments; Home shows a home icon plus `Home` when under `~`, the current segment is bold. When the pill is too narrow, leading segments scroll off under a left fade, and names longer than 24 characters (40 for the current one) are elided in the middle (`che…tor`). Clicking a segment navigates, a right-click opens the folder menu for that folder. Clicking empty pill space or `Ctrl+L` turns it into the **location entry** (below). `⋮` at the right end opens the folder menu for the cwd. |
| Location entry | the pill while editing | Renders the core CLI buffer: entering it sends `FocusCliCommand` + `Paste("cd <quoted cwd>/")`, and the pill shows the text after `cd `. The text starts selected: the first printable key, `Backspace`, `Delete` or paste replaces it (the app sends `Ctrl+U` + `Paste("cd ")` first); any other key keeps it. T041 completion opens under the pill. `Enter` runs `cd` through the engine (an invalid path shows the engine error in the status bar), `Esc` restores the pill. The CLI bar stays idle meanwhile. |
| Folder menu | `Popup::menu` from `⋮` or a segment's context menu | New Folder… (`Shift+Ctrl+N`: a modal name prompt → `AppEvent::NewFolder` → engine `mkdir`), Open in Console (`:`; navigates first for a non-current segment), Reload (`r` / `F5`, current folder only), Add to Bookmarks (saves to `bookmarks.toml` under the folder's name; prompts on clash, T125), Copy Location (copies the path), Paste (`Ctrl+V`, current folder only, reads the OS file clipboard and runs engine `cp`/`mv`, T125), Select All (disabled, `v1.5`), Properties (`Alt+Return`: `AppEvent::ShowProperties`, previews the folder in the preview pane now). |
| View split button | header bar, right | The left half toggles List / Grid. `▾` opens List/Grid, Show Hidden Files, Sort by Name / Size / Type / Modified + Reversed (`AppEvent::SetSort`) and Preview Pane (with the needed width when the window is too narrow). |
| Search entry | `Panel::top` under the header, only while `Focus::Cli(Filter)` or a filter is applied | Centred rounded entry, at most 480 px wide, that renders the core filter state: `/` and the header search button focus it. Typing filters live, `Enter` keeps the filter and focuses the list with the entry still showing, `Esc` or `×` clears and hides it. The CLI bar never shows the `/` prompt on desktop. |
| Tab bar | `Panel::top` below the header and search entry | Shown only while 2 or more tabs are open, or always with `ui.tab_bar = "always"`. Pinned Explorer tab + closable document tabs + reusable `Output` tab; right-side shortcut hint (`Ctrl+Tab next tab · :q close tab`). |
| Sidebar | `Panel::left`, drawn right after the status bar so it spans the full height above it | Header-height strip ordered `[☰] CliFExp [🔍]` (T125): the ☰ **app menu** (zoom row − 100% +, Style row System \| Dark \| Light `[ui] appearance`, Undo / Redo disabled v1.5, Preferences `Ctrl+,`, Keyboard Shortcuts `Ctrl+?`, Help `?`, About CliFExp, Quit `q`), the `CliFExp` title (also a drag area with client decorations), and **🔍 Search Home** (`Ctrl+Shift+F`), which toggles an inline search entry that runs a case-insensitive home-only (`~`) search skipping hidden folders, `.git` and `node_modules` unless `show_hidden` is on, streaming up to 1,000 result links into the output panel (opening a link reveals the entry in Explorer; `Ctrl+C` stops the job). Below it: Places as rounded pill rows, a **Bookmarks** section read from `bookmarks.toml` (missing targets dimmed with `?`; right-click offers Rename and Remove), and Devices (`Filesystem`) separated by rules; there are no section titles. `F9` or the header toggle hides / shows it. It hides by itself below 640 logical px (zoom counts); a manual toggle holds until the width crosses 640 again. |
| Main viewport | `CentralPanel` | Explorer file table (`Name` with file-type icons & Git badges, `Size`/item count, `Type`, `Modified`) or the active Help / Output page (`DocViewer`; the Output page shows the T058 result cursor, click selects, double-click opens). Documents open in document windows, not here (T074). |
| Status bar | `Panel::bottom`, drawn first: the bottom row of the window at full width, under the sidebar too | Mode pill badge (`NORMAL` blue, `VIEWER` green, `COMMAND` orange, `PREVIEW` purple), context summary + inline key hints, and right-aligned `Sort · Hidden · Tab i/n · Item k/m`. Mode mapping (T043): CLI focus in either `:` or `/` mode is `COMMAND`. The image modal and document/output tabs are `VIEWER`. `PREVIEW` is reserved for the floating preview overlays (T044/Phase 5). Otherwise the mode is `NORMAL`. Sort direction is shown as `asc`/`desc`, because egui's default fonts have no arrow glyphs. |
| Integrated CLI bar | `Panel::bottom` above the status bar, right of the sidebar, styled like the VS Code terminal panel | Flat terminal-style panel (`extreme_bg_color` fill, no input box or icon): monospace `: ` prompt line, idle placeholder `: Type a command — …` with `: focus · ? help` right-aligned, accent top border when focused. Idle while the search entry or the location entry has focus. The command text wraps at the panel width and the panel grows upward (at least 40 px, at most 40% of the space right of the sidebar). Inline ghost-text completion is drawn weak after the cursor on the same wrapped line. The floating Autocomplete Popup (`DIRECTORIES` + `HISTORY` sections, ref: `3_command_autocomplete.png`) is anchored to the panel's top edge, left-aligned with the prompt text, and never covers the sidebar (T041). |

- **Keyboard Shortcuts dialog** (T068, `crates/clifexp/src/ui/shortcuts.rs`): `Ctrl+?` or the ☰ menu opens a modal card (at most
  1000×660 logical px and 90% of the window, dimmed backdrop). Header: search toggle, centred `Shortcuts` title, round `×`. Sections
  flow into two columns per page (one below 720 px) and are never split; a section taller than the page scrolls. Rows show keycap
  chips (`+` between keys pressed together, `/` between alternatives, which wrap onto extra lines, `Alt + 1 … 9` for digit
  ranges, Material glyphs for arrows and Enter), the description with a weak `coming soon` tag for features not built yet
  (none at the moment; the desktop leaves out the TUI-only `Document tab` rows), and the CLI equivalent in weak monospace. Numbered round page buttons at the bottom. Keys: `Esc` clears an
  active search, otherwise closes; `←`/`→` and `PgUp`/`PgDn` change page; `↑`/`↓`/`Tab`/`Shift+Tab` move a focus ring; any
  printable character opens the search, which filters all rows (description, key or CLI command) into one list with section
  headings and an empty state. Clicking outside the card closes it. While it is open, no app key fires; core focus does not
  change, so closing returns to where the user was. The rows come from `clifexp_core::state::shortcut_catalogue()` (§6).


- Places sidebar as built (T043): only places with a real directory are listed (Home, Desktop, Documents, Downloads, Pictures, Music, Videos from the OS user dirs, plus Projects when `~/projects`, `~/Projects`, `~/src`, `~/code` or `~/dev` exists), followed by a separator and `Filesystem` (`/` or the drive root; the `Devices` title was dropped in T066). `Recent`, `Starred` and `Trash` appear once their features exist (Trash: T077). The disk-space bar is pending: it needs a free/total-space query that `clifexp-platform` does not have yet.
- Full mouse support (click to select, double-click to open/enter dir, scroll wheel, click breadcrumbs/sidebar/tabs/TOC/links) alongside all keyboard shortcuts in §6.
- Floating overlays dim the Explorer viewport while keeping sidebar, header, tab bar, status bar, and CLI bar visible:
  - **Image preview modal** (`2_image_preview.png`): centered image with `<`/`>` arrows, floating zoom/fit/rotate/fullscreen pill toolbar, and bottom thumbnail filmstrip dock.
  - **Documents (adr/0023, PO decisions 2026-12-24; built by T051/T069/T074; design pages 4–7 `4_document_in_preview_pane.png`, `5_source_view_and_file_menu.png`, `6_document_window.png`, `7_document_window_source_view_and_menu.png`):** no floating document overlay and no document tabs on the desktop. Focusing a document previews it in the preview pane (formatted, capped, with a `Formatted | Source` switch and **Open in new window**). A double-click, right-click → Open (new Explorer entry context menu), `Enter`, `:open <file>` and `:tab <file>` open the document in its own window, with a header bar (Formatted | Source, title, find, `⋮` menu), a find bar, the `CONTENTS` panel and a hints footer (keys in adr/0023 §Decision 4). Markdown and HTML switch view mode with `v` or `:view`. The TUI keeps document tabs (PO, 2026-12-24).
  - **Document windows as built (T074, `crates/clifexp/src/ui/doc_window.rs`; PDF Page view T129, `crates/clifexp/src/ui/pdf_page_view.rs`):** one immediate viewport per document, 960×720
    logical px by default (minimum 360×240), titled `<file> — clifexp`. Opening a document that already has a window focuses it;
    at most 8 windows, counted together with image windows (the 9th gives `too many windows`). Regions: a header (title, parent folder, find button, `⋮`
    menu with Reload `r`, Print… `Ctrl+P` (PDF documents, T130; disabled with `no print service (portal or CUPS)` when neither portal nor CUPS is available, or with the real reason when the CUPS configuration is refused or CUPS answers an HTTP error; the CUPS fallback dialog shows the host and `not encrypted` for a remote TCP server, adr/0028), Export as Text… (PDF documents, T056), Copy Path, Show in Explorer, Close `q`; for PDFs a left-aligned
    `Page | Text` switch plus `-` / zoom menu / `+` / rotate controls in Page mode), the find bar under it
    (`/`; `Enter`/`Shift+Enter` next/previous, `Esc` closes; in PDF Page view shows `match i/n · Page p` and jumps to the match's page),
    the `CONTENTS` panel on the right (`t`, only when the window is at least 720 px wide; for PDFs shows `/Outlines` with an `Outline | Pages`
    switch when present or lazy page thumbnails otherwise), the body (continuous rasterized pages on a neutral canvas for PDF Page view, or
    monospace rows with 16 px margins and a thin scrollbar for text/Markdown/HTML/PDF Text view) and a footer with key
    hints and `Line l / total · pct%` (or editable `Page [ n ] / N · <zoom>` for PDF Page view). Non-PDF windows keep the bytes they rendered, so a resize re-wraps the same text and only `r`
    re-reads the file. Closing the main window closes every document window without an extra prompt.
  - **Image windows (adr/0023 §Amendment 2026-12-25, T123, `crates/clifexp/src/ui/image_window.rs`; screenshots `8_image_window.png`, `9_image_window_light.png`):** an image can also open in
    its own OS window, 1024×768 logical px by default (minimum 360×280), titled `<file> (<i>/<n>) — clifexp`. It hosts the modal's
    viewer (canvas, `<`/`>` arrows, zoom/fit/rotate/fullscreen pill, filmstrip shown by default and the dock hints) under a header
    (title, parent folder, `⋮` menu with Copy Path, Show in Explorer, Close `q`). A window opens from right-click → **Open in New
    Window** (images only), the modal pill's **Open in new window** button or `w` (the modal closes and the window keeps the gallery
    position), the preview pane's **Open in new window** button for an image, and `:window [<file>]`. `Enter`, a double-click and
    `:open <image>` follow `image.open_in` (`modal` by default; `window` opens a window). Opening an image that a window already
    shows focuses that window. Each window has its own decode target, gallery (fixed when the window opens) and thumbnails; `f`
    switches the OS window to fullscreen and hides the header and filmstrip. Closing the main window closes every image window.
  - **Confirm dialog** (and in v1.5 command palette & archive peek).

### Companion TUI (`clifexp-tui`, `ratatui`/`crossterm`)
Vertical `Layout` from top to bottom:

| Region | Height | Content |
|---|---|---|
| Tab bar | 1 | `1: Explorer <cwd~>` then `2: <name>` … The active tab is reverse-video in `[ ]`. ` *` marks a tab still loading. The bar truncates with `‹ ›` scroll markers when it overflows. |
| Main viewport | `Min(0)` | The Explorer, or the active document tab |
| Output panel | 0, or 1 + rows | Shown after a multi-line command result (T050): a title row `$ <command>  N lines` with `r: Re-run  t: Open in Tab  Esc: Close` (`running…  Ctrl+C: Stop` while a command runs), then the result with the cursor row reversed and selected rows marked |
| Status line | 1 | Context segments separated by ` │ ` (see §5) |
| CLI line | 1 | Prompt `: ` / `/ `, or an idle hint `Press : for commands, / to filter` |

Overlays (the image modal, confirm dialog, and in v1.5 the palette and archive peek) are drawn after the base layout
using `Clear` + `Block`. The image modal is centered at **80% × 80%** of the viewport (`image.modal_percent`) and at least 20×8 cells, or the whole frame in fullscreen (T047).
Below 40×12 terminal cells the app shows only the message "Terminal too small".

## 2. Focus & Modes (state machine)

```
                 ┌───────────── Esc / Enter(executed) ─────────────┐
                 ▼                                                 │
ExplorerNormal ──':'──▶ CliCommand ──Enter──▶ dispatch(script) ────┤
     │  ▲   └──'/'──▶ CliFilter (live filter as you type) ──Esc────┤  (Esc clears filter; Enter keeps it)
     │  │
     │  └── Esc / :close / n,p cycle ── ImageModal (overlay, viewport focus)
     │
     └── Enter on doc ──▶ DocumentTab(k) ── Alt+1 / :tab 1 / :tabclose ──▶ ExplorerNormal      (TUI)
     └── Enter on doc ──▶ DocumentWindow(id), a separate OS window; core focus stays put      (desktop, T074)
     └── w in the modal, :window, Open in New Window ──▶ ImageWindow(id), a separate OS window   (desktop, T123)
```

- Desktop document windows (T074) have their own key context, `DocumentWindow`. Keys typed in a window reach `update()` as
  `AppEvent::DocWindowKey` and never change the main window's focus or mode. The last focused window is remembered for
  main-window commands such as `:toc`.
- Desktop image windows (T123) have the key context `ImageWindow`. Their keys arrive as `AppEvent::ImageWindowKey` and act on
  that window only; the main window's focus, mode and image modal are unchanged.

- `Focus::Cli(_)` captures all printable keys. `Esc` returns to the previous viewport mode without executing.
- `:` and `/` are available from **every** viewport mode, including the image modal and document tabs (wireframe §3). Desktop document windows are the exception: there `/` opens the window's find bar and `:` does nothing.
- Only one overlay at a time in v1.0. Opening an image while a doc tab is active switches to tab 1 first.
  The modal belongs to the Explorer (gallery = images in the Explorer cwd).
- `ConfirmState` is a modal yes/no prompt (`y`/`n`/`Esc`) used for quit, permanent delete and overwrite.

## 3. Explorer View

Columns: `badge(1) │ name │ size(7, human) │ mtime(16, YYYY-MM-DD HH:MM) │ perms(10)`. Narrow terminals
drop columns in this order: perms, mtime, size.

- Directories first, then files. Case-insensitive natural sort by name (config `sort`: `name|size|mtime|ext`, `:sort` changes it in v1.0).
- Hidden entries are shown only when `show_hidden` is set (`ls -a` toggles it persistently for the session; key `.`).
- Symlinks show `name -> target` in dim style. Broken links are red.
- Git badge column: `M` modified, `U` untracked, `S` staged, `!` conflicted, blank when clean or outside a repo.
  A directory gets the "highest" badge of its descendants (S > M > U).
- Preview pane (exactly `preview_pane_columns(width)`, 40% rounded down, only when the terminal is ≥ 100 columns):
  - directory → its first N entries;
  - Markdown/HTML → a formatted peek at the pane width in the pane's view mode, with `Open to read the rest (Enter)` when more remains (T069, previews-and-renderers.md §1.1);
  - text/code → the first lines, syntax-highlighted;
  - image → dimensions and format;
  - other → metadata.
  - Preview loads are debounced by 80 ms on cursor movement.
- Rendering is virtualized: only visible rows are formatted (NFR-2).

### Desktop Explorer as built (T044, restyled in T067; `crates/clifexp/src/ui/explorer.rs`, `explorer.rs`)
- **Density** (`ui.density`, configuration.md §1): `comfortable` (default) has 48 px rows, 30 px icons, 128 px grid tiles with 56 px
  icons; `compact` has 28 px rows, 18 px icons, 112 px tiles with 40 px icons.
- **Rows:** no stripes and no column dividers. Hover and the cursor row use a rounded (8 px) fill inset 8 px from the list edges:
  the neutral `selected` token for the cursor and `hover` under the pointer. While the list has keyboard focus (core focus on the
  viewport and no overlay) the cursor row also gets a 2 px accent focus ring; the ring goes away while the CLI, search or location
  entry has focus. Text keeps its normal colours on the selected row. Hidden entries (dot files and the Windows hidden attribute)
  and entries currently staged as Cut (T125) are drawn at 55% opacity, icon and Git badge included.
- **Columns:** `Name` | `Size` (96 px) | `Type` (150 px) | `Modified` (150 px). Name takes the remaining width. Narrow lists drop Type, then Modified, then Size. The TUI's perms column is not shown; permissions appear in the preview pane.
  - `Name`: a Material file-type icon in the type colour (folder blue, image green, PDF red, HTML orange, code purple, data teal, archive brown, text and other grey), then the name. Live-filter matches are drawn in the accent colour and underlined. A symlink adds ` -> target` in weak text. Broken links and unreadable entries are red. The Git badge is a 16 px rounded pill after the name: `S` green, `M` amber, `U` dim red, `!` red.
  - `Size`: `N items` for folders (background child count, `—` until it arrives), the SI size for files (`clifexp_platform::meta::format_size_si`: `0 bytes`, `1 byte`, `255 bytes`, `1.5 kB`, `3.1 MB`, decimal 1000 steps), `—` otherwise. The TUI keeps `format_size`.
  - `Type`: derived from the extension through `classify_by_extension`, for example `Folder`, `PNG image`, `Markdown`, `Rust source`, `TOML document`, `Plain text` or `<EXT> file`. Labels are cached per extension.
  - `Modified`: in the local timezone, `Today, HH:MM`, `Yesterday, HH:MM`, the weekday name for 2–6 days ago, `Last week` for 7–13 days, otherwise `18 Dec 2026` (future dates too). Hovering a row shows the full timestamp, or the link target or error.
- **Header:** weak labels without dividers; a hovered label gets a rounded fill. Clicking a column sorts by it (Name→`name`, Size→`size`, Type→`ext`, Modified→`mtime`). Clicking the sorted column again flips the direction. Only the sorted column shows a Material up/down arrow.
- **Mouse:** a click selects the row (debounced preview). A double-click opens it. A right-click selects the row and opens the
  five-group entry menu (list and grid, T074/T125, adr/0026):
  1. **Open** (`Enter`) · **Open in New Window** (images) · **Open With…** (files only; XDG Portal `OpenURI` on Linux, disabled with `needs xdg-desktop-portal` when unavailable)
  2. **Cut** (`Ctrl+X`) · **Copy** (`Ctrl+C`) — staged on the OS file clipboard (`x-special/gnome-copied-files`, `text/uri-list`, `text/plain` on Linux)
  3. **Move to Trash** (`Delete`, via engine `rm --trash`: always the trash, also when `delete_mode = "permanent"`; `trash_fallback` applies when the trash is unavailable, T133)
  4. **Set as Background** (supported images only: png/jpg/bmp everywhere, webp on Linux/macOS; Linux portal preview or confirmation prompt elsewhere) · **Print…** (`Ctrl+P`, PDFs only, T130; XDG Portal `Print` with CUPS IPP fallback dialog, disabled with `no print service (portal or CUPS)` when neither is available, or with the real reason when the CUPS configuration is refused, adr/0028) · **Add to Bookmarks** (folders only)
  5. **Properties** (`Alt+Enter`, the pinned pane)
  `Esc` or a click outside closes it; keys go to the menu while it is open. The wheel scrolls without moving the cursor. Mouse back/forward buttons (X1/X2) step through directory history.
- **Grid view:** a virtualized tile grid with the same click, double-click and Git badge behaviour, rounded tile selection with the same tokens and focus ring, and icons sized by density. The cursor is still a flat index.
- **Preview pane:** a resizable right panel inside the central area, 38% of its width by default and between 220 px and 70% of it. It shows when `preview.enabled` is set and the central panel is at least `preview.min_width` columns (8 px each; 100 columns = 800 px). The view menu's "Preview Pane" switches it for the session.
  - Header: icon, name, type and size (SI). `Alt+Return` / Properties pins the current folder here until the selection changes.
    For a document (not pinned) an **Open in new window** button at the right opens its document window (T074).
  - Directory: item count and child list.
  - Text: the first lines in monospace with line numbers, highlighted like the code renderer (T053, `ui.theme`), or `Empty file`.
  - Image and other files: a large type icon and a metadata grid (format, dimensions, size, modified, permissions, link target).
  - Error: the message in red.
  - Until the preview for the selected entry arrives, a spinner is shown.

## 4. Tabs

- `TabSet { tabs: Vec<Tab>, active: usize }`. `tabs[0]` is the Explorer and cannot be closed.
- Opening a document that is already open focuses its existing tab (dedup by canonical path).
- `Ctrl+Tab` / `Ctrl+Shift+Tab`: next/previous tab (wraps). Fallbacks when the terminal can't report them: `gt` / `gT`, `Alt+.` / `Alt+,`.
- `Alt+1..9`: jump to tab n (9 = last tab). `:tab <n>` does the same and accepts any n.
- `:tab <file>` and `:tabnew <file>` are aliases (BRD v2.1 FR-1.2b):
  - A bare `:tabnew` gives the error `Usage: :tabnew <file> (multiple Explorer tabs are not supported)`. A bare `:tab` gives `Usage: :tab <num|file>`.
  - Supported document/data files (md, html, pdf, csv, tsv, json, parquet, source/text) open in a new tab, or focus the existing tab for that file.
  - Images open in the **floating image modal**, never in a tab (the gallery is built from the image's directory). On the desktop
    with `image.open_in = "window"` they open in an image window instead (T123).
  - Directories, archives, binaries and other unsupported types give the error `cannot open <kind> in a tab: <file>`.
- There is exactly one Explorer tab, which is pinned as tab 1 (FR-1.2a).
- `:tabclose` / `:q` on a doc tab closes it and focuses the tab to its left.
- Each document tab keeps its own `DocView` (rendered document, view mode, scroll, search, TOC visibility); the desktop preview pane
  and each document window have their own too, and a window opened from the pane starts in the pane's view mode. Switching tabs never
  reloads. A terminal resize re-renders open documents after 100 ms and keeps the first visible source line on top (T051).
- On the desktop (`windows_supported`), `Enter`, `:open <file>`, `:tab <file>` and `:tabnew <file>` on a document open or focus its
  document window (§1, T074) instead of a tab, so the desktop never shows document tabs. The Help and Output pages stay desktop
  tabs and render through the `DocViewer`.
- **4.4 (v2.0) `:vsplit [n]` (alias `:split`):** shows the active tab and tab n (default: the previous one) side by side. `Ctrl+W` toggles which pane is focused. `:only` leaves split view.

## 5. Status Line Segments

| Context | Segments |
|---|---|
| Explorer | `<cwd>` · `<n> items (<k> hidden)` · `filter: <q>` · ` <branch>` · `<sel n>` (v1.5) · job spinner |
| Image modal | `<file> (<i>/<n>)` · `<W>×<H>` · `<protocol>` · `n/p: Next/Prev  Esc: Close` |
| Document | `TAB <i>/<n>` · `<Kind>` · `Line <l>/<total> (<pct>%)` · `[page p/P]` (PDF Text) · `Ctrl+Tab: Next Tab  :q Close Tab` |
| Document (PDF Page) | `TAB <i>/<n>` · `PDF` · `Page <p>/<P>` · `<zoom>` · `[<deg>°]` · `<protocol>` · `[match i/n]` · `Ctrl+Tab: Next Tab  :q Close Tab` |
| Message | Overrides the line for 4 s (info) or until the next key (error). Color shows the level. |

## 6. Keymap (v1.0 defaults; remapping is out of scope until a config ADR adds it)

> **adr/0022 §9–10 & adr/0026 §4:** the bindings below stay as they are; the GNOME Files defaults are not adopted. Desktop shell chords (`crates/clifexp/src/input.rs` `SHELL_SHORTCUTS`; a test checks they collide with no binding in any `KeyContext`): `Ctrl+L` edit location, `Ctrl+Shift+F` Search Home (T125), `F9` sidebar, `Shift+Ctrl+N` new folder, `Alt+Return` properties (T066), `Ctrl+,` Preferences, and `Ctrl+?` Keyboard Shortcuts dialog (T068). Explorer desktop file keys (T125): `Ctrl+X` Cut, `Ctrl+C` Copy (when idle in the focused Explorer list; cancels running jobs otherwise; `Esc` clears messages), `Ctrl+V` Paste, `Delete` Move to Trash (runs `rm --trash`, never a permanent delete; `Shift+Delete` is not bound). The dialog (T068) and the Help tab (T057) are generated from the same shortcut catalogue (`clifexp-core` `state/shortcuts.rs`, `shortcut_catalogue()`).

### Global (any viewport mode)
| Key | Action |
|---|---|
| `:` | Focus CLI, command mode |
| `/` | Focus CLI, filter/search mode |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `Alt+1..9` (`Ctrl+1` alias) | Go to tab n |
| `Ctrl+C` | Cancel the running job; on desktop while the Explorer file list is focused and idle, Copy the focused entry (`:copy`, T125); otherwise clear the message (`Esc` also clears messages) |
| `?` | Open the help tab (keymap and command list rendered as a StyledDoc; see "Help as built (T057)" below this table) |
| `g o` | Show and focus the command output panel, or give focus back to the view (`:output`, T050) |
| `Ctrl` + `+`/`=` / `-` / `0` (desktop; `Cmd` on macOS) | Zoom the whole GUI in / out / reset, in 10% steps (egui `zoom_factor`, multiplied with the OS scale factor). The key translator leaves these chords to egui. Also in the ☰ menu |

**Help as built (T057).** `state/help.rs` writes the page as Markdown and renders it with the Markdown renderer at the tab
width, again on every resize or TOC toggle (in core, no worker; it has no source file). Sections: `Keyboard Shortcuts`
(one table per catalogue section: Keys, Action, Command), `Commands` (one `### :name` heading per UI command with usage,
aliases and summary) and `Shell Commands` (one `### name` heading per builtin with summary, aliases, clap usage and
flags). The keys follow the surface: the TUI omits desktop chords and document-window rows, the desktop omits
document-tab rows, like the Keyboard Shortcuts dialog. The TOC panel lists every heading; the TUI status bar labels the
tab `Help`. A golden snapshot pins the TUI page and a test checks that every listed key, UI command and builtin flag
appears in both pages.

### Explorer
| Key | Action |
|---|---|
| `j`/`↓`, `k`/`↑` | Cursor down / up |
| `g g` / `Home`, `G` / `End` | First / last |
| `Ctrl+D` / `Ctrl+U`, `PgDn` / `PgUp` | Half page / page |
| `l`/`→`/`Enter` | Enter directory, or open file (image → modal, doc → tab, other → info message) |
| `h`/`←`/`Backspace` | Parent directory (the cursor lands on the directory just left) |
| `.` | Toggle hidden files |
| `r` / `F5` | Reload |
| `~` | Home directory |
| `Alt+←` / `Alt+→` | Back / forward in directory history (desktop toolbar arrows do the same) |
| `q` | Quit (with confirm when jobs are running) |
| `Space` (v1.5) | Toggle selection and move down |

### Image modal
| Key | Action |
|---|---|
| `n`, `→`, `l` | Next image (wraps) |
| `p`, `←`, `h` | Previous image (wraps) |
| `Esc`, `q` | Close |
| `+`/`=` / `-` / `0` | Zoom in / out / fit (25 % steps, 10–800 %; T047) |
| `r` | Rotate 90° clockwise |
| `f` | Toggle fullscreen (the modal fills the viewport; the desktop hides the filmstrip) |
| `w` | Open the image in its own window (desktop, T123); the TUI reports `windows need the desktop app` |
| `Ctrl+h/j/k/l`, `Ctrl+←/↓/↑/→` (v1.5) | Pan when zoomed |

> In v1.0 `h`/`l` mean previous/next, per the wireframe's "< Prev (h)  Next (l) >". In v1.5, panning while zoomed
> uses `Ctrl+h/j/k/l` / `Ctrl+Arrows`, and plain `h`/`l`, `←`/`→` and `p`/`n` keep previous/next at any zoom level (PO-approved A17).

### Document tab
| Key | Action |
|---|---|
| `j/k`, `↓/↑` | Scroll a line |
| `Ctrl+D/U`, `PgDn/PgUp`, `Space` | Half page / page |
| `gg`, `G` | Top / bottom |
| `n` / `N` | Next / previous search match (after `/query`), with wraparound |
| `Esc` | Clear the search (T052) |
| `t` | Toggle TOC (same as `:toc`, Markdown/HTML); showing it focuses it (T054) |
| `Tab` | Swap focus between the TOC and the document (T054) |
| `j/k`, `↓/↑`, `g`/`G`, `Enter`, `Esc` (TOC focused) | Move to the next / previous / first / last heading and scroll there; `Enter` jumps and returns focus; `Esc` returns focus |
| `v` | Switch view mode: Formatted / Source (Markdown/HTML) or Page / Text (PDF; Text is the TUI default, T131) |
| `]` / `[` | Next / previous page (PDF) |
| `+`/`=` / `-` / `0` | Zoom in / out / toggle Fit Page & Fit Width (PDF Page view, T131) |
| `R` | Rotate 90° clockwise (PDF Page view, T131) |
| `Enter` (Output tab with result links) | Open the result on the cursor line (T058; the scroll keys move the cursor) |
| `q` | Close tab |

### Output panel (T050, adr/0021)
Opens with focus when a command prints 2 or more lines; `g o` or `:output` shows it again or gives focus back to the view.
While it has focus the key context is `OutputPanel` (the TUI CLI hint and status line, and the desktop status chip `OUTPUT`,
list its keys); `:`, `/`, `Ctrl+C`, `g t` and the other global keys still work, and `/` searches the panel. A desktop click
in the panel gives it focus and a click elsewhere takes it away; hovering a line shows `Copy`, `Open` (path or file:line) and
`Browser` (web address) buttons, and the title has `Re-run`/`Stop`, `Copy All`, `Open in Tab` and `×`.
| Key | Action |
|---|---|
| `j/k`, `↓/↑`, `Ctrl+d/u`, `PageDown/Up`, `Home`/`gg`, `End`/`G` | Move the line cursor |
| `Enter` | Open the line's result: file at its line (TUI tab, desktop window), folder in the Explorer, else its web address |
| `o` | Open the line's web address in the browser (`:output browse`) |
| `y` / `Y` | Copy the selection or the cursor line / every line |
| `v` | Start or end a line selection |
| `t` | Move the result into the Output tab |
| `r` | Run the command again |
| `+`, `=` / `-` | Taller / shorter (2 rows a step) |
| `n` / `N` | Next / previous search match |
| `Esc`, `q` | Clear the selection, then the search, then close the panel |

### Settings tab (T059)
Opened by `:settings`, `g s`, desktop `Ctrl+,` or ☰ Preferences; one Settings tab at most (`TabKind::Settings`, key context
`Settings`). The TUI draws a list (selected row marked `›`, current value in `‹ ›`, ASCII `>` and `< >`), the help line of the
selected row, a sample listing in the chosen icon theme while the icon row is selected, and where changes are saved. The desktop
draws the same rows as segmented buttons (a combo box for Zoom) with the selected row filled; a click changes the value.
| Key | Action |
|---|---|
| `j/k`, `↓/↑`, `gg`, `G` | Choose a setting |
| `l`, `→`, `Enter`, `Space` / `h`, `←` | Next / previous value (applied and saved at once; Zoom stops at 50% and 300%) |
| `q` | Close the tab |

### Document window (desktop, T074; PDF Page view T129)
| Key | Action |
|---|---|
| `j/k`, `↓/↑` | Scroll a line (or step in PDF Page view) |
| `Ctrl+D/U`, `PgDn/PgUp`, `Space` | Half page / page |
| `gg` / `Home`, `G` / `End` | Top / bottom (first / last page in PDF Page view) |
| `/` | Open the find bar (`:` and `/` do not reach the main CLI from a window) |
| `n` / `N` | Next / previous match (jumps to match's page in PDF Page view) |
| `t` | Toggle the `CONTENTS` panel (PDF: outline or page thumbnails) |
| `]` / `[` | Next / previous page (PDF, T056/T129) |
| `+`/`=` / `-` / `0` / `Ctrl`+wheel | Zoom in / out / cycle Fit Width & Fit Page (PDF Page view, T129) |
| `R` | Rotate 90° clockwise (PDF Page view, T129) |
| `Ctrl+P` | Print PDF (portal dialog or CUPS fallback, T130) |
| `v` | Formatted / Source (Markdown/HTML) or Page / Text (PDF, T129) |
| `r` | Reload from disk |
| `q`, `Ctrl+W`, OS close button | Close the window |
| `Esc` | Clear the search |

### Image window (desktop, T123)
| Key | Action |
|---|---|
| `n`, `→`, `l` / `p`, `←`, `h` | Next / previous image (wraps) |
| `+`/`=` / `-` / `0` | Zoom in / out / fit |
| `r` | Rotate 90° clockwise |
| `f` | Toggle OS fullscreen (hides the header and the filmstrip) |
| `Esc`, `q`, `Ctrl+W`, OS close button | Close the window |

## 7. Visual Defaults

- Use the terminal's 16-color palette by default so it follows user themes. Truecolor is used only for syntax highlighting when `COLORTERM` reports truecolor.
- Borders: `BorderType::Rounded` for the modal, plain for the preview divider.
- `NO_COLOR` is honored (styles drop to bold/underline/reverse only).
- **ASCII mode** (adr/0014): when the charset isn't UTF-8 (a legacy Windows code page, `TERM=dumb`, or a non-UTF-8 locale), borders use `+ - |`, and `↪ • ☐ ☑ │ ‹ ›` become `> * [ ] [x] | < >`. Snapshot variants are required for the main views.
  - Verified (T049, `crates/clifexp-tui/src/term_caps.rs`, `ui/mod.rs`): `TermEnv::ascii_rule()` sets `Config.ascii` at startup, and the same value is the
    image protocol's ASCII auto rule. `ui::ASCII_BORDER` (`+ - |`) draws the modal and the preview divider; `Symbols::ASCII` gives ` | `, `< `/` >`, `...` and `x`;
    `ui::ascii_text` rewrites `… ✓ — – ‹ › × │ • ↪ ☐ ☑ → ←` in status messages, status segments and tab labels (shortened paths included). Other non-ASCII text
    (file names) is shown as is. Snapshots: `explorer_ascii_glyphs_80x12`, `doc_tab_ascii_glyphs_80x12`, `image_modal_ascii_{16_colors,mono}_60x20`.
