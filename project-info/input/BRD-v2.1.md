# Business Requirements Document (BRD)

**Project Name:** Cross-Platform Terminal File Explorer (Rust)
**Document Version:** 2.1
**Status:** Approved for Technical Design. Consolidated on 2026-12-18 from BRD v2.0, the adopted items of the BRD v1.0 Draft and the product-owner decisions A13, A16–A18, Q1, Q3–Q8. The product owner should confirm the wording.
**Supersedes:** BRD v2.0 (`BRD-v2.0.md`) and BRD v1.0 Draft (`BRD.md`). Both are kept for history only. No external reconciliation table applies.

---

## 1. Executive Summary

The objective of this project is to build a high-performance, zero-mouse Terminal User Interface (TUI) file explorer in **Rust** that runs natively on **Linux, macOS, and Windows**. The application unifies cross-platform file management by embedding a Linux-compatible Command Line Interface (CLI) at the bottom of the screen, pairing native OS system execution with rich floating media modals, tabbed document/data readers, and developer-focused Git/workspace utilities. A later **Remote Extension (v2.5)** brings the same explorer and CLI to SFTP servers and S3-compatible object storage.

---

## 2. Business Goals & Objectives

- **Unified Cross-Platform CLI Experience:** Allow users to execute standard Linux commands (`ls`, `cp`, `mv`, `rm`, `cd`, `grep`, `tar`) and TUI control commands seamlessly on Windows, macOS, and Linux without WSL or external shells.
- **100% Keyboard & CLI Driven:** Eliminate all mouse dependencies by routing navigation, multi-file selection, modal controls, and tab management through keyboard bindings and the persistent bottom CLI.
- **Zero-Context-Switch Inspection:** Enable users to inspect images and archives in floating overlays while reading structured documents (PDF, Markdown, HTML) and data files (CSV, JSON, Parquet) in dedicated tabs.
- **Developer-First Productivity:** Integrate Git status awareness, undoable file transactions, background async execution, and cross-platform clipboard/bookmark tools into a single lightweight binary.
- **Local-to-Remote Continuity (v2.5):** Operate on remote servers and cloud buckets with the same commands and views used locally.

---

## 3. Target Audience

- Software engineers, DevOps engineers, and system administrators working across mixed OS environments (Windows, macOS, Linux) and with remote servers and cloud storage.
- Terminal power users looking for a fast, modern replacement for GUI file explorers and legacy terminal file managers (mc, ranger).

---

## 4. Functional Requirements

### 4.1 Core UI & Layout Architecture (v1.0)

- **FR-1.1 Multi-Pane Directory Explorer:** Display directory contents with file metadata (permissions, size, modified timestamp) and real-time Git status badges (`M`, `U`, `S`).
- **FR-1.2 Top Tab Management Bar:** Track the primary Explorer workspace (`Tab 1`) and open document/data preview tabs (`Tab 2..N`), controllable via keyboard (`Ctrl+Tab`, `Alt+<num>`) or CLI (`:tab <num>`, `:tab <file>`, `:tabnew <file>`, `:tabclose`).
  - **FR-1.2a Single Explorer Workspace:** `Tab 1` is permanently pinned as the single Explorer workspace. It cannot be closed, and multiple Explorer tabs are not supported.
  - **FR-1.2b `:tabnew` / `:tab <file>` Validation:** `:tab <file>` and `:tabnew <file>` are aliases for opening a document tab.
    - `<file>` is required. A bare `:tabnew` prints `Usage: :tabnew <file> (multiple Explorer tabs are not supported)` in the status/CLI feedback line.
    - `<file>` must be a supported document or data file (`.pdf`, `.md`, `.html`, `.csv`, `.json`, or a source/text file). Other types are rejected with an error message.
    - If `<file>` is an image (`:tabnew image.png` or `:tab image.png`), it is delegated to the Floating Image Modal without an error, so users don't need to remember whether a file opens in a modal or a tab.
- **FR-1.3 Persistent Bottom CLI Bar:** A command input bar anchored at the bottom of the viewport, focusable at any time via `:` (command mode) or `/` (search/filter mode).
- **FR-1.4 Zero-Mouse Operation:** Every UI state transition, scroll action, selection, and modal interaction must be executable exclusively via keyboard and bottom CLI commands.

### 4.2 Bottom CLI & Cross-Platform Linux Command Engine

- **FR-2.1 Native OS Command Translation (v1.0):** Parse Linux command syntax into an AST and execute native Rust filesystem APIs rather than spawning shell subprocesses.
  - *Navigation & Search:* `cd`, `pwd`, `ls` (`-l`, `-a`, `-h`), `find`, `grep`, `du`, `dd`.
  - *File Operations:* `cp` (`-r`), `mv`, `rm` (`-r`, `-f`, plus safe OS Trash/Recycle Bin routing), `mkdir` (`-p`), `touch`, `tar` / `zip` / `unzip`.
  - *UI Control Commands:* `:open <file>`, `:tab <num|file>`, `:tabnew <file>`, `:tabclose`, `:next`, `:prev`, `:close` / `:q`. (`:vsplit`/`:split` arrive in v2.0, see FR-4.4.)
  - *History & Completion:* Up/Down arrow command history and Tab completion for commands and paths.
- **FR-2.1a Delete Semantics (v1.0):**
  - `rm <file>` tries the OS Trash/Recycle Bin first. It never silently deletes permanently.
  - If the trash is unavailable or fails (e.g., over SSH without a desktop session, across read-only mount boundaries, inside minimal Docker containers), the bottom CLI prompts `Trash unavailable on this filesystem. Permanently delete <file>? [y/N]`.
  - `rm -f <file>` bypasses the trash and permanently deletes immediately without confirmation, matching standard Linux `rm -f` expectations.
  - `config.toml` option `trash_fallback = "prompt" | "permanent" | "error"` (default `"prompt"`).
- **FR-2.2 Path & Attribute Normalization (v1.0):** Automatically normalize `/` and `\` separators, Windows drive letters (`C:\`), and map Unix hidden files (`.dotfile`) to Windows `FILE_ATTRIBUTE_HIDDEN`.
- **FR-2.3 Visual Selection Variables & Chaining (v1.5):**
  - Support multi-file selection (`Space` or `:mark *.png`) and expose `$SEL` (selected files) and `$DIR` (current directory) variables inside the bottom CLI (e.g., `:cp $SEL ./backup/`).
  - Support command chaining via `&&` and `;`, including UI commands such as `cd` (e.g., `mkdir -p dist && mv $SEL dist/ && cd dist`).
- **FR-2.4 Fuzzy Command Palette & Undo Stack (v1.5):**
  - Display a floating fuzzy-autocomplete popup above the bottom CLI for commands, flags, file paths and bookmarks.
  - Maintain a session transaction log supporting `:undo` and `:redo` for reversible local file operations (`mv`, `cp`, `rename`, `trash`).
- **FR-2.5 Background Async Task Queue (v2.0):** Support appending `&` to long-running commands (e.g., `cp -r large_dir/ dest/ &`) to execute asynchronously in a background thread with a live progress indicator in the status bar.

### 4.3 Floating Media & Archive Modals

- **FR-3.1 Floating Image Preview Overlay (v1.0):** Opening an image (`.png`, `.jpg`, `.jpeg`, `.gif`, `.webp`, `.bmp`) displays a centered floating modal over the active directory view.
- **FR-3.2 Cross-Terminal Graphics Rendering (v1.0):** Automatically detect and render using Kitty, Sixel, or iTerm2 graphics protocols, falling back cleanly to Unicode half-block rendering on standard terminals and to **ASCII** rendering on legacy consoles (e.g., the default Windows Command Prompt without a UTF-8 code page).
- **FR-3.3 Directory Gallery Navigation (v1.0):** Cycle through all images in the current directory using `Next` (`Right Arrow` / `n` / `:next`) and `Previous` (`Left Arrow` / `p` / `:prev`), and dismiss with `Esc` or `:close`.
- **FR-3.4 Image Inspector (v1.5) & Diff (v2.0):**
  - Display image resolution, color format, file size and EXIF metadata in the modal footer (v1.5).
  - Support zoom (`+` / `-` / `:zoom <percent>`) and pan with `Ctrl+h/j/k/l` or `Ctrl+Arrow` keys (v1.5). Plain `h`/`l`, `Left`/`Right` and `p`/`n` stay reserved for Prev/Next at any zoom level.
  - Support `:diffimg` to compare two selected images side-by-side in a split floating modal (v2.0).
- **FR-3.5 Floating Archive Peek Modal (v1.5):** Opening `.zip`, `.tar.gz`, or `.7z` files opens a floating tree modal to inspect contents without extraction, with `:extract` to unpack.

### 4.4 Tabbed Document & Data Readers

- **FR-4.1 Dedicated Document Tabs (v1.0):** Opening documents or structured data files spawns a new tab in the top bar without disturbing the Explorer directory state.
- **FR-4.2 Core Document Renderers (v1.0):**
  - **Markdown (`.md`):** Render headings, styled emphasis, lists, tables, and syntax-highlighted code blocks, plus a toggleable Table of Contents outline (`:toc`).
  - **HTML (`.html`):** Render clean, readable structured terminal text with links and formatting preserved.
  - **PDF (`.pdf`):** Extract and render scrollable/paginated text with page indicators, `:page <num>` navigation and `:export txt` support.
  - **Source Code & Text:** Render with line numbers and full syntax highlighting.
  - **Data files in v1.0:** `.csv`, `.tsv` and `.json` open as syntax-highlighted text tabs (readable and searchable). v1.5 upgrades them to the interactive table viewer (FR-4.3).
  - **Reader Controls:** Vertical scrolling (`j`/`k`, PageUp/PageDown), in-document search (`/query`), and quick switching back to the Explorer.
- **FR-4.3 Interactive Data Table Viewer (v1.5):** Opening `.csv`, `.tsv`, `.json` or `.parquet` files renders an interactive terminal spreadsheet supporting column sorting (`:sort <col>`) and row filtering (`/query`).
- **FR-4.4 Split-Pane Tab Comparison (v2.0):** Support `:vsplit` (alias `:split`) to view two open tabs side-by-side within the main viewport.

### 4.5 Developer & Cross-Platform Utilities (v1.5)

- **FR-5.1 Native Git Integration:** Show the current branch in the status bar (v1.0, with the FR-1.1 badges), and support `:git diff` and `:git log` in dedicated tabs (v1.5).
- **FR-5.2 Cross-Platform Bookmarks:** Save and jump to named directory aliases (`:bookmark work`, `:jump work`) persisted in a cross-platform config file. One bookmark name may map to a different path per OS (e.g., `work` → `C:\Users\Dev\Projects` on Windows and `~/projects` on macOS/Linux).
- **FR-5.3 System Clipboard Integration:** Support `:yank path` and `:yank content` to copy file paths, text, or images directly to the native Windows/macOS/Linux clipboard.

### 4.6 Remote Extension (v2.5)

- **FR-6.1 Remote Backends (priority order):**
  1. **SFTP** (SSH File Transfer Protocol), covering Linux/macOS servers and Windows OpenSSH, implemented with `russh` / `russh-sftp`.
  2. **S3-compatible object storage** (AWS S3, Cloudflare R2, MinIO).
- **FR-6.2 Connection & Authentication:**
  - `:connect <host-alias|uri>` (e.g., `:connect prod-web` resolved from `~/.ssh/config`, `:connect sftp://user@host/path`, `:connect s3://bucket/prefix`). Connected locations can be browsed with `cd` like local directories.
  - SSH agent and key-based authentication (`~/.ssh/id_ed25519`, `~/.ssh/id_rsa`, identities from `~/.ssh/config`).
  - Interactive password/passphrase prompt in the bottom CLI bar (masked input) as a fallback when no SSH agent or key is available. Secrets are never persisted.
  - S3 credentials: the standard AWS credential chain by default (`AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_SESSION_TOKEN`, `AWS_REGION`, `~/.aws/credentials`, `~/.aws/config`, including SSO and assumed roles).
  - Named remotes in `config.toml` for R2, MinIO and Backblaze B2, so users can run `:connect r2-assets` without overriding global AWS environment variables:
    ```toml
    [remotes.r2-assets]
    type = "s3"
    bucket = "my-assets"
    endpoint = "https://<account_id>.r2.cloudflarestorage.com"
    region = "auto"
    credential_profile = "r2"   # optional lookup in ~/.aws/credentials
    ```
- **FR-6.3 Access Mode:**
  - Read-write for the core operations: `ls`, `cd`, `cp` (download/upload), `mv`, `rm`, `mkdir`.
  - Read-only streaming previews: remote files are downloaded to a temporary cache to be viewed in the Floating Image Modal or a Document Tab.
- **FR-6.4 Remote Safety:**
  - Remote `rm` always requires an explicit confirmation prompt, because no OS Trash/Recycle Bin exists remotely.
  - `:undo` is blocked for remote mutations.
- **FR-6.5 Architectural Boundary (from v1.0):** All filesystem access goes through a `VirtualFs` trait, so remote backends plug in without changing the local engine. The local engine must not take on remote dependencies before v2.5.

---

## 5. Non-Functional Requirements

- **NFR-1 Cross-Platform Support:** Full feature parity across Windows 10/11 (Windows Terminal, PowerShell, Command Prompt), macOS (iTerm2, Terminal.app, Kitty, WezTerm), and Linux (Alacritty, Kitty, GNOME Terminal, tmux).
- **NFR-2 Performance:** Directory rendering for 10,000+ local entries must complete in `< 50ms`, and UI input response latency must stay `< 16ms` (including while remote operations are in progress).
- **NFR-3 Terminal State Safety:** Panic hooks and exit handlers must always restore terminal raw mode and exit the alternate screen cleanly.
- **NFR-4 Distribution:** Distributed as a single, zero-dependency static binary for `x86_64` and `ARM64` targets across Windows, macOS, and Linux.

---

## 6. Release Roadmap Summary

| Phase | Target Scope | Key Deliverables |
|---|---|---|
| **v1.0 (MVP)** | Core Explorer & Previews | Multi-pane TUI, Bottom CLI (`cd`, `ls`, `cp`, `mv`, `rm`, `grep`, …), single Explorer tab + document tabs (`:tab`/`:tabnew <file>`), Floating Image Modal (`Next`/`Prev`, ASCII fallback), Tabbed Viewer (PDF, Markdown, HTML, Code), `VirtualFs` boundary. |
| **v1.5** | Power CLI & Data Tools | `$SEL` variables, `&&` chaining, Fuzzy autocomplete, `:undo` stack, CSV/JSON/Parquet table viewer, Image zoom/EXIF, Archive peek, Git diff/log, Bookmarks (per-OS) & Clipboard. |
| **v2.0** | Concurrency & Layouts | Background async task queue (`&`), Side-by-side tab `:vsplit`, Image diff modal. |
| **v2.5** | Remote Extension | SFTP (priority 1) and S3-compatible storage (priority 2): `:connect`, read-write core operations, cached read-only previews, remote safety rules. |

---

## 7. Recommended Rust Crate Stack

- **TUI & Layout:** `ratatui`, `crossterm`
- **Image & Graphics:** `ratatui-image`, `image`, `kamadak-exif`
- **Documents & Data:** `pulldown-cmark` (MD), `html2text` (HTML), `pdf-extract` / `lopdf` (PDF), `syntect` (Code), `csv` + `serde_json` + `parquet` (Data tables)
- **Filesystem, Search & Archives:** `walkdir`, `ignore`, `grep-searcher`, `fs_extra`, `trash`, `zip`, `tar`, `flate2`
- **CLI Parsing & Fuzzy Search:** `clap` / `nom`, `nucleo`
- **Dev & OS Utilities:** `git2` (Git), `arboard` (Clipboard), `directories` (Cross-platform config paths)
- **Remote (v2.5):** `russh` + `russh-sftp` (SFTP); S3 client chosen in technical design (must support the AWS standard chain incl. SSO/assumed roles, e.g. `aws-config` + `aws-sdk-s3` or `object_store`)

---

## 8. Product Identity, Licensing & Distribution

- **Name:** `clifexp` (CLI File Explorer) is the binary name, crate name and repository slug.
- **Config paths:** Linux `$XDG_CONFIG_HOME/clifexp/config.toml` (default `~/.config/clifexp/config.toml`), macOS `~/Library/Application Support/clifexp/config.toml`, Windows `%APPDATA%\clifexp\config.toml`. Overridable with the `--config <path>` CLI flag or the `CLIFEXP_CONFIG` environment variable, for portable and CI setups.
- **License:** dual-licensed `MIT OR Apache-2.0`.
- **Distribution:**
  1. **GitHub Releases (primary):** automated via GitHub Actions. Pre-built static archives and SHA256 checksums for `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `x86_64-apple-darwin`, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc`.
  2. **crates.io** (`cargo install clifexp`): published automatically on tagged releases.
  3. **Post-v1.0:** Homebrew tap, Scoop and Winget manifests.

---

## 9. Out of Scope

- Mouse click, drag-and-drop, or scroll-wheel event handling.
- In-app binary editing (hex editor) or WYSIWYG document editing (read-only previewing only).
- Multiple Explorer workspaces / Explorer tabs.
- Remote protocols other than SFTP and S3-compatible storage: legacy FTP/FTPS, SMB, WebDAV.
- Undo of remote mutations.
