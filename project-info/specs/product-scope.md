# Spec: Product Scope & Requirement Catalog

- **Status:** Living — derived from `input/BRD-v2.1.md` (canonical) and `input/wireframe.md`
- **Last updated:** 2026-12-21 (rev 6: Desktop GUI pivot per adr/0020 — `egui`/`eframe` primary desktop app + `clifexp-tui` companion binary)

## 0. Input Documents

| File | Role |
|---|---|
| `input/BRD-v2.1.md` | **Canonical BRD.** It supersedes v2.0 and the v1.0 Draft and absorbs the PO decisions of 2026-12-18. No reconciliation table applies |
| `input/wireframe.md` | Authoritative for layout, state machine and the context matrix |
| `input/BRD-v2.0.md`, `input/BRD.md` (v1.0 Draft) | History only. Do not plan from them |

This file maps each BRD requirement to a release and to the spec that details it. It also records the engineering
interpretations (§3) of points the BRD and wireframe leave open.

## 1. Product Summary

A fast, cross-platform native **Desktop File Explorer** written in pure Rust (`egui`/`eframe`) for Linux, macOS and
Windows, with an integrated bottom CLI command bar and a companion terminal binary (`clifexp-tui`) sharing the same Rust core crates. Its main parts are:

- A GUI File Explorer with metadata columns, Git badges, resizable preview pane, and full mouse + keyboard navigation.
- A persistent bottom CLI bar that runs Linux-style commands through native Rust filesystem APIs (`VirtualFs`). It never starts a shell.
- A floating GPU-rendered image modal with gallery navigation.
- Rich document and data reader tabs (Markdown, HTML, PDF, syntax-highlighted code/text).
- A companion TUI binary (`clifexp-tui`) for terminal/SSH environments.
- From v2.5, the same explorer and CLI over SFTP and S3-compatible storage.

Name: **`clifexp`** (primary desktop binary, crate prefix, repo slug) and **`clifexp-tui`** (companion terminal binary). License: **MIT OR Apache-2.0** (adr/0018, adr/0020).

## 2. Requirement Catalog (BRD v2.1 IDs)

| ID | Requirement (short) | Release | Detailed in |
|---|---|---|---|
| FR-1.1 | Explorer list with permissions, size, mtime, Git badges (`M`,`U`,`S`) | v1.0 | ui-layout-and-state.md §3, filesystem-platform.md §4, git-integration.md |
| FR-1.2 | Top tab bar: Explorer = tab 1, documents = tab 2..N; `Ctrl+Tab`, `Alt+<n>`, `:tab <n|file>`, `:tabnew <file>`, `:tabclose` | v1.0 | ui-layout-and-state.md §4 |
| FR-1.2a | Single pinned Explorer tab; no multiple Explorer workspaces | v1.0 | ui-layout-and-state.md §4 |
| FR-1.2b | `:tabnew`/`:tab <file>` validation: bare → usage error; image → floating modal; unsupported type → error. Desktop: a document opens in a window (adr/0023, built in T074) | v1.0 | ui-layout-and-state.md §4, command-language.md §5 |
| FR-1.3 | Persistent bottom CLI, focus via `:` (command) and `/` (filter/search) | v1.0 | ui-layout-and-state.md §2, command-language.md |
| FR-1.4 | Keyboard-first + full mouse support in Desktop GUI: every action reachable by keyboard/CLI as well as mouse | v1.0 | ui-layout-and-state.md §6 (keymap), adr/0020 |
| FR-2.1 | Linux command syntax → AST → native Rust FS ops: `cd pwd ls find grep du dd cp mv rm mkdir touch tar zip unzip`, UI commands, history and Tab completion | v1.0 | command-language.md |
| FR-2.2 | Path separator / drive-letter normalization; dotfile ↔ `FILE_ATTRIBUTE_HIDDEN` | v1.0 | filesystem-platform.md §2–3 |
| FR-2.3 | Multi-select (`Space`, `:mark <glob>`), `$SEL` / `$DIR`, `&&` and `;` chaining incl. UI commands (`cd`) | v1.5 | command-language.md §6–7 |
| FR-2.4 | Fuzzy palette for commands/flags/paths/bookmarks; `:undo` / `:redo` for local `mv cp rename trash` | v1.5 | command-language.md §9, architecture.md §6 |
| FR-2.5 | Trailing `&` → background task with status-bar progress | v2.0 | command-language.md §8, architecture.md §5 |
| FR-3.1 | Floating centered image modal (`png jpg jpeg gif webp bmp`); on the desktop also image windows (`image.open_in`, `:window`, T123) | v1.0 | previews-and-renderers.md §2, ui-layout-and-state.md §1 |
| FR-3.2 | Desktop GUI: native GPU texture rendering (`egui`); `clifexp-tui`: Kitty / Sixel / iTerm2 + half-block/ASCII fallback | v1.0 | previews-and-renderers.md §2.2, adr/0020, adr/0014 |
| FR-3.3 | Gallery `n`/`→`/`:next`, `p`/`←`/`:prev`, `Esc`/`:close` | v1.0 | previews-and-renderers.md §2.3 |
| FR-3.4 | Image info footer (resolution, color type, size, EXIF), zoom/pan (v1.5); `:diffimg` (v2.0) | v1.5 / v2.0 | previews-and-renderers.md §2.4 |
| FR-3.5 | Archive peek modal (`zip`, `tar.gz`, `7z`) + `:extract` | v1.5 | previews-and-renderers.md §4 |
| FR-4.1 | Documents open in new tabs, Explorer state untouched. **Desktop (adr/0023, PO 2026-12-24):** documents open in their own window instead (T074: one per document, at most 8), and are previewed in the preview pane on focus; the TUI keeps tabs | v1.0 | ui-layout-and-state.md §4, adr/0023 |
| FR-4.2 | Renderers: Markdown (+`:toc`), HTML, PDF (page indicators, `:page`, `:export txt`), code/text; reader controls | v1.0 | previews-and-renderers.md §3 |
| FR-4.3 | CSV/TSV/JSON/Parquet table viewer with `:sort <col>` and `/query` row filtering | v1.5 | previews-and-renderers.md §5 |
| FR-4.4 | `:vsplit` (alias `:split`) two tabs side-by-side | v2.0 | ui-layout-and-state.md §4.4 |
| FR-5.1 | Git branch in status bar (v1.0); `:git diff`, `:git log` tabs (v1.5) | v1.0 / v1.5 | git-integration.md |
| FR-5.2 | Bookmarks `:bookmark`, `:jump`, persisted, with optional per-OS targets | v1.5 | configuration.md §3 |
| FR-5.3 | `:yank path`, `:yank content` (text and images) to system clipboard | v1.5 | configuration.md §4 |
| FR-6.1 | Remote backends: SFTP (priority 1, `russh`/`russh-sftp`), S3-compatible (priority 2) | v2.5 | filesystem-platform.md §10, adr/0016 |
| FR-6.2 | `:connect <ssh-alias|uri>`; SSH agent/keys/`~/.ssh/config`; masked password/passphrase prompt in the CLI bar | v2.5 | filesystem-platform.md §10, command-language.md §5 |
| FR-6.3 | Read-write core ops (`ls cd cp mv rm mkdir`); read-only previews via temp cache | v2.5 | filesystem-platform.md §10 |
| FR-6.4 | Remote `rm` always confirms; `:undo` blocked for remote mutations | v2.5 | filesystem-platform.md §10, command-language.md §9 |
| FR-6.5 | All FS access through the `VirtualFs` trait from v1.0; no remote dependencies in the local engine before v2.5 | v1.0 (boundary) | architecture.md §8, adr/0015, adr/0016 |
| NFR-1 | Windows 10/11 (incl. Command Prompt), macOS, Linux; terminal matrix | all | quality-and-nfr.md §2 |
| NFR-2 | 10k-entry local dir render < 50 ms; input latency < 16 ms (also during remote ops) | v1.0 | quality-and-nfr.md §1 |
| NFR-3 | Terminal always restored on panic / exit | v1.0 | architecture.md §4 |
| NFR-4 | Single static binary, x86_64 + ARM64 × 3 OSes | v1.0 | adr/0011, quality-and-nfr.md §4 |

## 3. Engineering Interpretations (the BRD and wireframe leave these open)

| # | Point | Interpretation used |
|---|---|---|
| A1 | `:vsplit` before v2.0 | Parsed in v1.0–v1.5, returns "available in v2.0". |
| A4 | Wireframe enum "Tab 0 = Explorer" vs. UI "1 = Explorer" | User-facing numbering is 1-based. Internal indices are 0-based. |
| A5 | FS commands entered while the image modal / doc tab is focused "execute in background" | v1.0 runs them synchronously on a worker thread while the UI keeps rendering, then refreshes the explorer. User `&` jobs are v2.0. |
| A6 | `rm`: Linux hard delete vs. "optional safe OS Trash routing" | Local `rm` tries the trash first. If the trash is unavailable, `trash_fallback` applies (default prompt). `rm -f` deletes permanently with no prompt. Root guards always apply (adr/0017, PO Q4). Remote `rm` always confirms, even with `-f` (FR-6.4). |
| A7 | Where `ls`/`grep`/`find`/`du` output goes | Status line for 0–1 lines, otherwise the reusable Output tab (adr/0006). |
| A8 | "Multi-pane" explorer not drawn in the wireframe | v1.0: list pane + preview pane (preview hidden below 100 columns). |
| A9 | `:next`/`:prev` per context | Exactly as in the wireframe context matrix (command-language.md §5). |
| A10 | Wireframe `Ctrl+1` vs. BRD `Alt+<num>` | Both are bound; `Alt+1..9` is canonical. |
| A11 | `dd` in a file explorer | Subset `if= of= bs= count= skip= seek= status=`, regular files only. |
| A12 | BRD v2.0 recommended `tokio` | The local engine has no tokio (adr/0003). Remote backends run on a contained runtime (adr/0016). |
| A13 | `:tab`/`:tabnew` with an image or an unsupported type | **PO-approved 2026-12-18.** Images (`:tabnew image.png` or `:tab image.png`) go to the floating image modal with no error. Unsupported types → `cannot open <kind> in a tab: <file>`. A bare `:tabnew` → `Usage: :tabnew <file> (multiple Explorer tabs are not supported)`. |
| A14 | `:mark` naming | `:mark` = selection. Bookmarks use `:bookmark`/`:jump`. |
| A16 | Data files before the table viewer exists | **PO-approved 2026-12-18.** v1.0 opens `.csv`, `.tsv` and `.json` as syntax-highlighted text tabs (syntect), which are readable and searchable. v1.5 upgrades them to the interactive table viewer. |
| A17 | Image pan keys | **PO-approved 2026-12-18.** `Ctrl+h/j/k/l` and `Ctrl+←/↓/↑/→` pan a zoomed image. Plain `h`/`l`, `←`/`→` and `p`/`n` stay previous/next at any zoom level. |
| A18 | Config paths | **PO-approved 2026-12-18:** Linux `$XDG_CONFIG_HOME/clifexp/config.toml` (default `~/.config/clifexp/config.toml`), macOS `~/Library/Application Support/clifexp/config.toml`, Windows `%APPDATA%\clifexp\config.toml`. `--config <path>` > `$CLIFEXP_CONFIG` > default. The PO's sign-off also names `ProjectDirs`, which on Windows would add a `config\` level. The approved literal paths win, and they are built with `BaseDirs` (adr/0018), which honors `XDG_CONFIG_HOME` on Linux. |

## 4. Explicit Non-Goals

- No spawning of `sh`, `cmd.exe` or PowerShell for the built-in commands. Pipes `|` and redirections `> <` are unsupported.
- No WebView / Electron runtime (100% pure Rust `egui`/`eframe` for Desktop GUI; `clifexp-tui` keeps mouse capture disabled in terminal mode).
- No multiple Explorer workspaces.
- No remote filesystems before v2.5. In v2.5, only SFTP and S3-compatible storage: no FTP/FTPS, SMB or WebDAV. No undo of remote mutations.
- No file editing (no built-in editor, hex editor or WYSIWYG), and no plugin system.
- No WSL dependency on Windows.
- PDF rendering is text extraction only: no raster page rendering, no OCR.

## 5. Open Questions

No product questions are open. Resolved by the PO on 2026-12-18 and absorbed into BRD v2.1:

| # | Topic | Decision | Recorded in |
|---|---|---|---|
| Q1 | Name | `clifexp` for the binary, crates and repo. PO-specified config paths | adr/0018, filesystem-platform.md §7 |
| Q2 | MSRV | Latest stable at bootstrap, pinned in `rust-toolchain.toml` (engineering default, not a PO item) | T001 |
| Q3 | License | `MIT OR Apache-2.0` | adr/0018 |
| Q4 | Trash on headless Linux | Trash first, then `trash_fallback = prompt|permanent|error` (default prompt). `rm -f` = immediate permanent delete | adr/0017 |
| Q5 | Distribution | GitHub Releases (primary, 6 targets plus SHA256), crates.io on tags, post-v1.0 Homebrew/Scoop/Winget | adr/0018, T063, T095 |
| Q6 | Remote scope | SFTP then S3. Read-write core ops, cached previews, safety rules | adr/0016 |
| Q7 | Single BRD | BRD v2.1 issued | input/BRD-v2.1.md |
| Q8 | S3 credentials | AWS standard chain (incl. SSO and assumed roles) plus named `[remotes.<name>]` with `endpoint`/`credential_profile` | configuration.md §1, filesystem-platform.md §10 |
| A13 | `:tab`/`:tabnew` with an image or an unsupported type | **PO-approved 2026-12-18.** Images (`:tabnew image.png` or `:tab image.png`) go to the floating image modal with no error. Unsupported types → `cannot open <kind> in a tab: <file>`. A bare `:tabnew` → `Usage: :tabnew <file> (multiple Explorer tabs are not supported)`. |

The interpretations A13, A16, A17 and A18 (§3) were signed off by the PO on 2026-12-18. Nothing is pending review.
