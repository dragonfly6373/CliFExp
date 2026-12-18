<!--
RECONSTRUCTED 2026-12-18 by Claude Code from the copy of input/BRD.md (v2.0) read earlier in the same session,
after input/BRD.md was replaced by a v1.0 Draft. The text is verbatim. The roadmap table was converted from embedded HTML
to Markdown, and the chatbot's trailing "how would you like to proceed" prompt was dropped. Authoritative per the user's decision
(see specs/product-scope.md §0).
-->

# Business Requirements Document (BRD)

**Project Name:** Cross-Platform Terminal File Explorer (Rust)
**Document Version:** 2.0
**Status:** Approved for Technical Design

---

## 1. Executive Summary

The objective of this project is to build a high-performance, zero-mouse Terminal User Interface (TUI) file explorer in **Rust** that runs natively on **Linux, macOS, and Windows**. The application unifies cross-platform file management by embedding a Linux-compatible Command Line Interface (CLI) at the bottom of the screen, pairing native OS system execution with rich floating media modals, tabbed document/data readers, and developer-focused Git/workspace utilities.

---

## 2. Business Goals & Objectives

- **Unified Cross-Platform CLI Experience:** Allow users to execute standard Linux commands (`ls`, `cp`, `mv`, `rm`, `cd`, `grep`, `tar`) and TUI control commands seamlessly on Windows, macOS, and Linux without WSL or external shells.
- **100% Keyboard & CLI Driven:** Eliminate all mouse dependencies by routing navigation, multi-file selection, modal controls, and tab management through keyboard bindings and the persistent bottom CLI.
- **Zero-Context-Switch Inspection:** Enable users to inspect images and archives in floating overlays while reading structured documents (PDF, Markdown, HTML) and data files (CSV, JSON) in dedicated tabs.
- **Developer-First Productivity:** Integrate Git status awareness, undoable file transactions, background async execution, and cross-platform clipboard/bookmark tools into a single lightweight binary.

---

## 3. Target Audience

- Software engineers, DevOps engineers, and system administrators working across mixed OS environments (Windows, macOS, Linux).
- Terminal power users looking for a fast, modern replacement for GUI file explorers and legacy terminal file managers.

---

## 4. Functional Requirements

### 4.1 Core UI & Layout Architecture (v1.0)

- **FR-1.1 Multi-Pane Directory Explorer:** Display directory contents with file metadata (permissions, size, modified timestamp) and real-time Git status badges (`M`, `U`, `S`).
- **FR-1.2 Top Tab Management Bar:** Track the primary Explorer workspace (`Tab 1`) and open document/data preview tabs (`Tab 2..N`), controllable via keyboard (`Ctrl+Tab`, `Alt+<num>`) or CLI (`:tab <num>`, `:tabclose`, `:vsplit`).
- **FR-1.3 Persistent Bottom CLI Bar:** A command input bar anchored at the bottom of the viewport, focusable at any time via `:` (command mode) or `/` (search/filter mode).
- **FR-1.4 Zero-Mouse Operation:** Every UI state transition, scroll action, selection, and modal interaction must be executable exclusively via keyboard and bottom CLI commands.

### 4.2 Bottom CLI & Cross-Platform Linux Command Engine

- **FR-2.1 Native OS Command Translation (v1.0):** Parse Linux command syntax into an AST and execute native Rust filesystem APIs rather than spawning shell subprocesses.
  - *Navigation & Search:* `cd`, `pwd`, `ls` (`-l`, `-a`, `-h`), `find`, `grep`, `du`, `dd`.
  - *File Operations:* `cp` (`-r`), `mv`, `rm` (`-r`, `-f`, plus optional safe OS Trash/Recycle Bin routing), `mkdir` (`-p`), `touch`, `tar` / `zip` / `unzip`.
  - *UI Control Commands:* `:open <file>`, `:tab <file>`, `:next`, `:prev`, `:close` / `:q`, `:vsplit`.
- **FR-2.2 Path & Attribute Normalization (v1.0):** Automatically normalize `/` and `\` separators, Windows drive letters (`C:\`), and map Unix hidden files (`.dotfile`) to Windows `FILE_ATTRIBUTE_HIDDEN`.
- **FR-2.3 Visual Selection Variables & Chaining (v1.5):**
  - Support multi-file selection (`Space` or `:mark *.png`) and expose `$SEL` (selected files) and `$DIR` (current directory) variables inside the bottom CLI (e.g., `:cp $SEL ./backup/`).
  - Support command chaining via `&&` and `;` (e.g., `mkdir -p dist && mv $SEL dist/`).
- **FR-2.4 Fuzzy Command Palette & Undo Stack (v1.5):**
  - Display a floating fuzzy-autocomplete popup above the bottom CLI for commands, flags, and file paths.
  - Maintain a session transaction log supporting `:undo` and `:redo` for reversible file operations (`mv`, `cp`, `rename`, `trash`).
- **FR-2.5 Background Async Task Queue (v2.0):** Support appending `&` to long-running commands (e.g., `cp -r large_dir/ dest/ &`) to execute asynchronously in a background thread with a live progress indicator in the status bar.

### 4.3 Floating Media & Archive Modals

- **FR-3.1 Floating Image Preview Overlay (v1.0):** Opening an image (`.png`, `.jpg`, `.jpeg`, `.gif`, `.webp`, `.bmp`) displays a centered floating modal over the active directory view.
- **FR-3.2 Cross-Terminal Graphics Rendering (v1.0):** Automatically detect and render using Kitty, Sixel, or iTerm2 graphics protocols, falling back cleanly to Unicode half-block rendering on standard terminals.
- **FR-3.3 Directory Gallery Navigation (v1.0):** Cycle through all images in the current directory using `Next` (`Right Arrow` / `n` / `:next`) and `Previous` (`Left Arrow` / `p` / `:prev`), and dismiss with `Esc` or `:close`.
- **FR-3.4 Image Inspector & Diff Tools (v1.5):**
  - Display image resolution, color format, and EXIF metadata in the modal footer.
  - Support zoom (`+` / `-` / `:zoom <percent>`) and pan (`h/j/k/l`).
  - Support `:diffimg` to compare two selected images side-by-side in a split floating modal.
- **FR-3.5 Floating Archive Peek Modal (v1.5):** Opening `.zip`, `.tar.gz`, or `.7z` files opens a floating tree modal to inspect contents without extraction, with `:extract` to unpack.

### 4.4 Tabbed Document & Data Readers

- **FR-4.1 Dedicated Document Tabs (v1.0):** Opening documents or structured data files spawns a new tab in the top bar without disturbing the Explorer directory state.
- **FR-4.2 Core Document Renderers (v1.0):**
  - **Markdown (`.md`):** Render headings, styled emphasis, lists, tables, and syntax-highlighted code blocks, plus a toggleable Table of Contents outline (`:toc`).
  - **HTML (`.html`):** Render clean, readable structured terminal text with links and formatting preserved.
  - **PDF (`.pdf`):** Extract and render scrollable/paginated text with `:page <num>` navigation and `:export txt` support.
  - **Source Code & Text:** Render with line numbers and full syntax highlighting.
- **FR-4.3 Interactive Data Table Viewer (v1.5):** Opening `.csv`, `.tsv`, or `.json` files renders an interactive terminal spreadsheet supporting column sorting (`:sort <col>`) and row filtering (`/query`).
- **FR-4.4 Split-Pane Tab Comparison (v2.0):** Support `:vsplit` to view two open tabs side-by-side within the main viewport.

### 4.5 Developer & Cross-Platform Utilities (v1.5)

- **FR-5.1 Native Git Integration:** Show current branch in the status bar, file status badges in the explorer, and support `:git diff` and `:git log` in dedicated tabs.
- **FR-5.2 Cross-Platform Bookmarks:** Save and jump to named directory aliases (`:bookmark work`, `:jump work`) persisted in a cross-platform config file.
- **FR-5.3 System Clipboard Integration:** Support `:yank path` and `:yank content` to copy file paths, text, or images directly to the native Windows/macOS/Linux clipboard.

---

## 5. Non-Functional Requirements

- **NFR-1 Cross-Platform Support:** Full feature parity across Windows 10/11 (Windows Terminal, PowerShell), macOS (iTerm2, Terminal.app, Kitty, WezTerm), and Linux (Alacritty, Kitty, GNOME Terminal, tmux).
- **NFR-2 Performance:** Directory rendering for 10,000+ entries must complete in `< 50ms`; UI input response latency must stay `< 16ms`.
- **NFR-3 Terminal State Safety:** Panic hooks and exit handlers must always restore terminal raw mode and exit the alternate screen cleanly.
- **NFR-4 Distribution:** Distributed as a single, zero-dependency static binary for `x86_64` and `ARM64` targets across Windows, macOS, and Linux.

---

## 6. Release Roadmap Summary

| Phase | Target Scope | Key Deliverables |
|---|---|---|
| **v1.0 (MVP)** | Core Explorer & Previews | Multi-pane TUI, Bottom CLI (`cd`, `ls`, `cp`, `mv`, `rm`, `grep`), Floating Image Modal (`Next`/`Prev`), Tabbed Viewer (PDF, Markdown, HTML, Code). |
| **v1.5** | Power CLI & Data Tools | `$SEL` variables, `&&` chaining, Fuzzy autocomplete, `:undo` stack, CSV/JSON table viewer, Image zoom/EXIF, Archive peek, Git status/diff, Bookmarks & Clipboard. |
| **v2.0** | Concurrency & Layouts | Background async task queue (`&`), Side-by-side tab `:vsplit`, Image diff modal. |

---

## 7. Recommended Rust Crate Stack

- **TUI & Layout:** `ratatui`, `crossterm`
- **Image & Graphics:** `ratatui-image`, `image`, `kamadak-exif`
- **Documents & Data:** `pulldown-cmark` (MD), `html2text` (HTML), `pdf-extract` (PDF), `syntect` (Code), `csv` + `serde_json` (Data tables)
- **Filesystem, Search & Archives:** `walkdir`, `ignore`, `grep-searcher`, `fs_extra`, `trash`, `zip`, `tar`, `flate2`
- **CLI Parsing & Fuzzy Search:** `clap` / `nom`, `nucleo`
- **Dev & OS Utilities:** `git2` (Git), `arboard` (Clipboard), `tokio` (Async background tasks), `directories` (Cross-platform config paths)
