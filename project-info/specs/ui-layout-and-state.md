# Spec: UI Layout, Modes & Keymap

- **Status:** Living — Desktop UI visual source: `project-info/ui-design/` (`PencilDesign.epgz`, `png/1_explorer.png`–`4_document_preview.png`, `prototype/index.html`); TUI source: `input/wireframe.md` §1–4
- **ADRs:** 0004 (state machine), 0006 (output routing), 0020 (Desktop GUI `egui`/`eframe` + `clifexp-tui`), 0008 (TUI images), 0022 (proposed: GNOME Files–style desktop refresh)

## 1. Screen Layout

### Desktop GUI (`clifexp`, `eframe`/`egui` — ref: `project-info/ui-design/png/1_explorer.png`–`4_document_preview.png`)
Native OS window with docked panels, laid out like VS Code: a full-height sidebar on the left, a
full-width status bar at the bottom, and the header, tab bar, main viewport and command panel stacked to
the right of the sidebar.

```
┌────────────┬────────────────────────────────────────────────────┐
│ >_  <-  -> │ Home > projects > app       [search][list][grid][=]│  header
│────────────├────────────────────────────────────────────────────┤
│ Home       │ ~/projects/app | README.md x | ...   Ctrl+Tab      │  tab bar
│ Recent     ├────────────────────────────────────────────────────┤
│ ...        │ Name            Size      Type        Modified     │  main viewport
│ Projects   │ src             12 items  Folder      Today        │  (+ right preview pane)
│ Trash      │ ...                                                │
│────────────│                                                    │
│ Filesystem │                                                    │
│ disk usage ├────────────────────────────────────────────────────┤
│            │ : cp README.md ~/projects/...    : focus · ? help  │  command panel (grows upward)
├────────────┴────────────────────────────────────────────────────┤
│ NORMAL  14 items · 1 selected   Sort: Name · Tab 1/4 · Item 7/14│  status bar (full width)
└─────────────────────────────────────────────────────────────────┘
```

Panel order in `ui::draw` decides which bar spans what: status bar → places sidebar → header → tab bar →
command panel (height computed before the panel from the wrapped command text) → central panel.

The PNG exports in `ui-design/png/` predate this shell layout (2026-12-23). `PencilDesign.epgz` is the
source of truth until they are re-exported.

> **Planned refresh (adr/0022 proposed, Phase 2.6: T066/T067).** The table below describes the shell as built (T043/T044).
> T066 moves back/forward into the header next to a single rounded **location pill**: `/` segments, scroll-off fade, middle
> elision, a `Ctrl+L` editable entry and a `⋮` folder menu. A **view split button** replaces the list/grid/preview buttons, and
> the ☰ app menu moves to a new **sidebar header strip** (search, title, menu). On desktop the `/` filter is shown in a centred
> **search entry** under the header instead of the CLI bar; the core state is still `Focus::Cli(Filter)`. The tab bar hides while
> only the Explorer tab is open. T067 restyles the list: comfortable 48 px rows, rounded inset selection, SI sizes and
> friendly dates. T068 adds a Keyboard Shortcuts dialog (`Ctrl+?`, ☰ menu) generated from the keymap. Rewrite this section when
> T066–T068 land.

| Region | Panel | Content |
|---|---|---|
| Header toolbar | `TopBottomPanel::top` (right of the sidebar) | Interactive path breadcrumbs (`Home | projects | app`) starting at the sidebar's right edge, Search button (`🔍`), List/Grid view toggle, Preview toggle, Menu (`☰`). No centered folder title (the window title still shows `<folder> — clifexp`). |
| Tab bar | `TopBottomPanel::top` below the header (right of the sidebar) | Pinned Explorer tab (`~/projects/app`) + closable document tabs (`README.md ×`, `architecture.pdf ×`) + reusable `Output` tab; right-side shortcut hint (`Ctrl+Tab next tab · :q close tab`). |
| Places sidebar | `SidePanel::left`, drawn right after the status bar so it spans the full height above it | Header-height top strip with the app icon (`>_`) and Back/Forward history (`←` `→`) above a divider aligned with the header's bottom edge, then quick places (`Home`, `Recent`, `Starred`, `Documents`, `Downloads`, `Pictures`, `Projects`, `Trash`), divider, Devices/Remotes (`Filesystem`, `USB Drive`, `sftp` in v2.5), and bottom disk-space bar (`182 GB free of 476 GB`). |
| Main viewport | `CentralPanel` | Explorer file table (`Name` with file-type icons & Git badges, `Size`/item count, `Type`, `Modified`) or active document/output tab (`DocViewer` + right-hand `CONTENTS` TOC panel). |
| Status bar | `TopBottomPanel::bottom`, drawn first: the bottom row of the window at full width, under the sidebar too (VS Code status bar) | Mode pill badge (`NORMAL` blue, `VIEWER` green, `COMMAND` orange, `PREVIEW` purple), context summary + inline key hints, and right-aligned `Sort · Hidden · Tab i/n · Item k/m`. Mode mapping (T043): CLI focus in either `:` or `/` mode is `COMMAND`. The image modal and document/output tabs are `VIEWER`. `PREVIEW` is reserved for the floating preview overlays (T044/Phase 5). Otherwise the mode is `NORMAL`. Sort direction is shown as `asc`/`desc`, because egui's default fonts have no arrow glyphs. |
| Integrated CLI bar | `TopBottomPanel::bottom` above the status bar, right of the sidebar (same width as the header/breadcrumbs), styled like the VS Code terminal panel | Flat terminal-style panel (`extreme_bg_color` fill, no input box or icon): monospace `: ` / `/ ` prompt line, idle placeholder `: Type a command — …` with `: focus · ? help` right-aligned, accent top border when focused. The command text wraps at the panel width and the panel grows upward (at least 40 px, at most 40% of the space right of the sidebar). Inline ghost-text completion is drawn weak after the cursor on the same wrapped line. The floating Autocomplete Popup (`DIRECTORIES` + `HISTORY` sections, ref: `3_command_autocomplete.png`) is anchored to the panel's top edge, left-aligned with the prompt text, and never covers the sidebar (T041). |

- Places sidebar as built (T043): only places with a real directory are listed (Home, Desktop, Documents, Downloads, Pictures, Music, Videos from the OS user dirs, plus Projects when `~/projects`, `~/Projects`, `~/src`, `~/code` or `~/dev` exists), followed by `Devices` → `Filesystem` (`/` or the drive root). `Recent`, `Starred` and `Trash` appear once their features exist (Trash: T077). The disk-space bar is pending: it needs a free/total-space query that `clifexp-platform` does not have yet.
- Full mouse support (click to select, double-click to open/enter dir, scroll wheel, click breadcrumbs/sidebar/tabs/TOC/links) alongside all keyboard shortcuts in §6.
- Floating overlays dim the Explorer viewport while keeping sidebar, header, tab bar, status bar, and CLI bar visible:
  - **Image preview modal** (`2_image_preview.png`): centered image with `<`/`>` arrows, floating zoom/fit/rotate/fullscreen pill toolbar, and bottom thumbnail filmstrip dock.
  - **Document preview overlay** (`4_document_preview.png`): centered rich document card with right-hand `CONTENTS` TOC sidebar, search highlights, `t open in tab` promotion, and `Esc close preview`.
  - **Confirm dialog** (and in v1.5 command palette & archive peek).

### Companion TUI (`clifexp-tui`, `ratatui`/`crossterm`)
Vertical `Layout` from top to bottom:

| Region | Height | Content |
|---|---|---|
| Tab bar | 1 | `1: Explorer <cwd~>` then `2: <name>` … The active tab is reverse-video in `[ ]`. ` *` marks a tab still loading. The bar truncates with `‹ ›` scroll markers when it overflows. |
| Main viewport | `Min(0)` | The Explorer, or the active document tab |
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
     └── Enter on doc ──▶ DocumentTab(k) ── Alt+1 / :tab 1 / :tabclose ──▶ ExplorerNormal
```

- `Focus::Cli(_)` captures all printable keys. `Esc` returns to the previous viewport mode without executing.
- `:` and `/` are available from **every** viewport mode, including the image modal and document tabs (wireframe §3).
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
- Preview pane (40% width, only when the terminal is ≥ 100 columns):
  - directory → its first N entries;
  - text/code → the first lines, syntax-highlighted;
  - image → dimensions and format;
  - other → metadata.
  - Preview loads are debounced by 80 ms on cursor movement.
- Rendering is virtualized: only visible rows are formatted (NFR-2).

### Desktop Explorer as built (T044, `crates/clifexp/src/ui/explorer.rs`, `explorer.rs`)
- **Columns:** `Name` | `Size` (96 px) | `Type` (150 px) | `Modified` (150 px). Name takes the remaining width. Narrow lists drop Type, then Modified, then Size. The TUI's perms column is not shown; permissions appear in the preview pane.
  - `Name`: a Material file-type icon in the type colour (folder blue, image green, PDF red, HTML orange, code purple, data teal, archive brown, text and other grey), then the name. Live-filter matches are drawn in the accent colour and underlined. A symlink adds ` -> target` in weak text. Broken links and unreadable entries are red. The Git badge is a 16 px rounded pill after the name: `S` green, `M` amber, `U` dim red, `!` red.
  - `Size`: `N items` for folders (background child count, `—` until it arrives), the human size for files, `—` otherwise.
  - `Type`: derived from the extension through `classify_by_extension`, for example `Folder`, `PNG image`, `Markdown`, `Rust source`, `TOML document`, `Plain text` or `<EXT> file`. Labels are cached per extension.
  - `Modified`: in the local timezone, `Today, HH:MM`, `Yesterday, HH:MM`, otherwise `18 Dec 2026`. Hovering a row shows the full timestamp, or the link target or error.
- **Header:** clicking a column sorts by it (Name→`name`, Size→`size`, Type→`ext`, Modified→`mtime`). Clicking the sorted column again flips the direction. A Material up/down arrow marks the sorted column.
- **Mouse:** a click selects the row (debounced preview). A double-click opens it. The wheel scrolls without moving the cursor. Mouse back/forward buttons (X1/X2) step through directory history. Rows are striped and highlight on hover.
- **Grid view:** a virtualized tile grid with the same click, double-click and Git badge behaviour. The cursor is still a flat index.
- **Preview pane:** a resizable right panel inside the central area, 38% of its width by default and between 220 px and 70% of it. It shows when `preview.enabled` is set and the central panel is at least `preview.min_width` columns (8 px each; 100 columns = 800 px). The header toolbar's split-view toggle and the menu's "Preview pane" switch it for the session.
  - Header: icon, name, type and size.
  - Directory: item count and child list.
  - Text: the first lines in monospace with line numbers (no syntax highlighting yet), or `Empty file`.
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
  - Images open in the **floating image modal**, never in a tab (the gallery is built from the image's directory).
  - Directories, archives, binaries and other unsupported types give the error `cannot open <kind> in a tab: <file>`.
- There is exactly one Explorer tab, which is pinned as tab 1 (FR-1.2a).
- `:tabclose` / `:q` on a doc tab closes it and focuses the tab to its left.
- Each document tab keeps its own `scroll`, `search` and `toc_visible` state. Switching tabs never reloads.
- **4.4 (v2.0) `:vsplit [n]` (alias `:split`):** shows the active tab and tab n (default: the previous one) side by side. `Ctrl+W` toggles which pane is focused. `:only` leaves split view.

## 5. Status Line Segments

| Context | Segments |
|---|---|
| Explorer | `<cwd>` · `<n> items (<k> hidden)` · `filter: <q>` · ` <branch>` · `<sel n>` (v1.5) · job spinner |
| Image modal | `<file> (<i>/<n>)` · `<W>×<H>` · `<protocol>` · `n/p: Next/Prev  Esc: Close` |
| Document | `TAB <i>/<n>` · `<Kind>` · `Line <l>/<total> (<pct>%)` · `[page p/P]` (PDF) · `Ctrl+Tab: Next Tab  :q Close Tab` |
| Message | Overrides the line for 4 s (info) or until the next key (error). Color shows the level. |

## 6. Keymap (v1.0 defaults; remapping is out of scope until a config ADR adds it)

> **Planned (adr/0022 §9–10, proposed):** the bindings below stay as they are; the GNOME Files defaults are not adopted. Phase 2.6
> adds only new chords for new desktop actions: `Ctrl+L` edit location, `F9` sidebar, `Shift+Ctrl+N` new folder, `Alt+Return`
> properties and `Ctrl+?` Keyboard Shortcuts dialog. The dialog (T068) and the Help tab (T057) are generated from the same
> `clifexp-core` shortcut catalogue, built from these tables.

### Global (any viewport mode)
| Key | Action |
|---|---|
| `:` | Focus CLI, command mode |
| `/` | Focus CLI, filter/search mode |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `Alt+1..9` (`Ctrl+1` alias) | Go to tab n |
| `Ctrl+C` | Cancel the running job, otherwise clear the message |
| `?` | Open the help tab (keymap and command list rendered as a StyledDoc) |
| `Ctrl` + `+`/`=` / `-` / `0` (desktop; `Cmd` on macOS) | Zoom the whole GUI in / out / reset, in 10% steps (egui `zoom_factor`, multiplied with the OS scale factor). The key translator leaves these chords to egui. Also in the ☰ menu |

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
| `Ctrl+h/j/k/l`, `Ctrl+←/↓/↑/→` (v1.5) | Pan when zoomed |

> In v1.0 `h`/`l` mean previous/next, per the wireframe's "< Prev (h)  Next (l) >". In v1.5, panning while zoomed
> uses `Ctrl+h/j/k/l` / `Ctrl+Arrows`, and plain `h`/`l`, `←`/`→` and `p`/`n` keep previous/next at any zoom level (PO-approved A17).

### Document tab
| Key | Action |
|---|---|
| `j/k`, `↓/↑` | Scroll a line |
| `Ctrl+D/U`, `PgDn/PgUp`, `Space` | Half page / page |
| `gg`, `G` | Top / bottom |
| `n` / `N` | Next / previous search match (after `/query`) |
| `t` | Toggle TOC (same as `:toc`, Markdown/HTML) |
| `]` / `[` | Next / previous page (PDF) |
| `q` | Close tab |

## 7. Visual Defaults

- Use the terminal's 16-color palette by default so it follows user themes. Truecolor is used only for syntax highlighting when `COLORTERM` reports truecolor.
- Borders: `BorderType::Rounded` for the modal, plain for the preview divider.
- `NO_COLOR` is honored (styles drop to bold/underline/reverse only).
- **ASCII mode** (adr/0014): when the charset isn't UTF-8 (a legacy Windows code page, `TERM=dumb`, or a non-UTF-8 locale), borders use `+ - |`, and `↪ • ☐ ☑ │ ‹ ›` become `> * [ ] [x] | < >`. Snapshot variants are required for the main views.
  - Verified (T049, `crates/clifexp-tui/src/term_caps.rs`, `ui/mod.rs`): `TermEnv::ascii_rule()` sets `Config.ascii` at startup, and the same value is the
    image protocol's ASCII auto rule. `ui::ASCII_BORDER` (`+ - |`) draws the modal and the preview divider; `Symbols::ASCII` gives ` | `, `< `/` >`, `...` and `x`;
    `ui::ascii_text` rewrites `… ✓ — – ‹ › × │ • ↪ ☐ ☑ → ←` in status messages, status segments and tab labels (shortened paths included). Other non-ASCII text
    (file names) is shown as is. Snapshots: `explorer_ascii_glyphs_80x12`, `doc_tab_ascii_glyphs_80x12`, `image_modal_ascii_{16_colors,mono}_60x20`.
