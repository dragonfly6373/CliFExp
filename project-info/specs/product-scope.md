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
| FR-5.2 | Bookmarks: `bookmarks.toml` store & desktop sidebar (v1.1, T125); `:bookmark`, `:jump` CLI commands (v1.5, T092), persisted with optional per-OS targets | v1.1 / v1.5 | configuration.md §3, ui-layout-and-state.md §1 |
| FR-5.2a | Desktop shell additions: sidebar Search Home (`Ctrl+Shift+F`), OS file clipboard Cut/Copy/Paste, Move to Trash (`Delete`), Open With…, Set as Background (images) | v1.1 | adr/0026, ui-layout-and-state.md §1/§3/§6 |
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
- No OCR for PDFs (v1.1 adds pure-Rust raster page rendering via `hayro` alongside text extraction; see adr/0027).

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
| R1 | v1.0.0 platforms | **PO, 2026-12-25:** v1.0.0 is released for Linux only; the macOS and Windows checks and release targets move to T127 (v1.1 plan). CI still builds and tests on all three OSes. The remaining Linux checks (other terminals, Wayland/KDE, mouse paths) were skipped as well and moved to T127. |
| R2 | PDF viewer in v1.1 | **PO, 2026-12-25:** pages rendered with hayro, Page view default on the desktop, page view in the TUI too, printing through the portal with a CUPS fallback. Lifts the §4 non-goal "no raster page rendering" from v1.1 (OCR stays out). | adr/0027, T128–T131 | quality-and-nfr.md §2 and §4, T062, T127 |

The interpretations A13, A16, A17 and A18 (§3) were signed off by the PO on 2026-12-18. Nothing is pending review.

## 6. v1.0 Traceability Matrix (T065, 2026-12-25)

Evidence for every v1.0 requirement (§2) and interpretation (§3). Test names are Rust tests (`crate: file → test`), run by
`cargo test --all-features --locked` (819 tests, green on 2026-12-25). "Script" rows are repeatable checks in `scripts/`.
"Open" marks evidence that needs a machine or a CI run this repository has not had; each open item is listed in T062 or T065.

| ID | Evidence | Status |
|---|---|---|
| FR-1.1 | core/platform: `git.rs → fixture_repo_badges_and_directory_aggregation`, `large_repo_guard_skips_badges_when_over_threshold`; tui: `ui/tests.rs → git_badges_arrive_after_dir_loaded_before_and_after_render`, `explorer_narrow_width_{80,60,45}x20_*` (perms, size, mtime columns); engine: `nav.rs → cd_and_ls_report_permission_denied` | Met |
| FR-1.2 | core: `ui_commands.rs → tab_number_in_{explorer,modal,document_tab}_*`, `tabclose_in_explorer_is_an_error`, `open_in_document_tab_opens_a_new_tab`; `update.rs → tab_wraparound_alt_9_and_tab_number`, `tab_open_dedup_by_canonical_path_and_preserves_state` | Met |
| FR-1.2a | core: `ui_commands.rs → explorer_tab_cannot_be_closed_or_duplicated` | Met |
| FR-1.2b | core: `ui_commands.rs → tab_file_and_tabnew_follow_fr_1_2b_in_every_context`; desktop windows: `doc_windows.rs → opening_again_focuses_the_existing_window`, `at_most_eight_windows_are_open` | Met |
| FR-1.3 | core: `update.rs → cli_enter_emits_run_command_raw_line_and_filter_keeps_query`; tui: `ui/tests.rs → cli_focused_100x30`, `cli_focused_160x40`; script: `smoke-tui.py` (filter, commands) | Met |
| FR-1.4 | core: `shortcuts.rs → every_binding_and_chord_is_in_the_catalogue`; desktop: `explorer.rs → clicking_the_sorted_column_toggles_direction`, `ui/explorer.rs → entry_menu_offers_a_new_window_for_images_only`, `completion.rs → clicking_a_row_accepts_it`; real-window checks per task (T044–T074, T123, T124). Mouse paths not clicked on Linux are in T062's carried lists | Met on Linux; other OSes open (T062) |
| FR-2.1 | engine: `lexer.rs`, `parser.rs`, `expand.rs`, `exec.rs`, `nav.rs`, `fileops.rs`, `rm.rs`, `disk.rs`, `archive.rs`, `search.rs`, `glob_fs.rs` (every builtin: success, conflict, error, cancel); core: `update.rs → cli_history_dedup_prefix_and_no_mutation`, `completion.rs → arrows_browse_history_when_no_popup_is_shown`; `help.rs → every_key_command_and_flag_appears_in_the_rendered_help` | Met |
| FR-2.2 | platform: `path.rs → normalization_table_cases`, `normalize_is_idempotent_{unix,windows}`; `hidden.rs → dotfile_name_rule`, `windows_hidden_attribute_set_and_detected`, `macos_uf_hidden_detected`; engine: `nav.rs → cd_reaches_the_drive_root_both_ways` | Met (Windows tests run on the Windows CI job) |
| FR-3.1 | core: `update.rs → image_modal_cycles_next_and_prev_with_wrap`, `image_hosts.rs → enter_on_an_image_follows_the_open_in_setting_on_the_desktop_only`, `the_modal_pops_out_into_a_window_keeping_the_gallery_position`; tui: `ui/tests.rs → image_modal_*_60x20`; script: `smoke-tui.py` (modal) | Met |
| FR-3.2 | tui: `image.rs → detection_uses_the_picker_protocol`, `forced_halfblocks_ascii_and_none_skip_the_query`, `ascii_rule_beats_detection`, `term_caps.rs → windows_rule_uses_the_code_page_host_and_font`; core: `update.rs → zoomed_decodes_stay_within_the_texture_limit`; bench `ascii_frame_200x60_*` | Met for halfblocks/ASCII and the desktop; Kitty/iTerm2/sixel terminals open (T062) |
| FR-3.3 | core: `ui_commands.rs → next_cycles_image_in_modal`, `prev_cycles_image_in_modal`, `close_in_modal_closes_the_modal`; script: `smoke-tui.py` (n/p with wrap) | Met |
| FR-4.1 | core: `update.rs → tab_open_dedup_by_canonical_path_and_preserves_state`; `doc_windows.rs → *`; tui: `ui/tests.rs → preview_formatted_markdown_peek_120x16`; Phase 5 gate (PO-confirmed 2026-12-25) | Met |
| FR-4.2 | render: `markdown_golden.rs`, `html_golden.rs → page_at_{40,70}_columns`, `pdf_golden.rs → text_heavy_at_60_columns`, `multi_column_at_80_columns`, `scanned_and_failed_pages_at_40_columns`, `code_golden.rs`; core: `update.rs → brackets_and_page_move_between_pdf_pages_in_a_tui_tab`, `export_txt_writes_the_pdf_text_and_asks_before_overwriting`; tui: `document_tab_toc_focused_100x30` | Met |
| FR-5.1 (v1.0 part) | platform: `git.rs → detached_head_shows_short_sha7`, `non_repo_dir_returns_none`; tui: `git_status_detached_head_large_repo_and_non_repo` | Met |
| FR-6.5 | platform: `vfs.rs → conformance_local_fs`, `conformance_mem_fs`; core: `event.rs → load_dir_handler_lists_vfs_and_reports_errors`; script: `check-dep-direction.sh`; `cargo tree -e normal -i tokio` prints nothing | Met |
| NFR-1 | script: `smoke-tui.py` 26/26 on 12 Linux setups (T062 ledger); `check-terminal-restore.py` | v1.0 is Linux only (PO, 2026-12-25). Linux scripted matrix met (T062); other Linux terminals, Wayland/KDE, macOS and Windows skipped for v1.0 and moved to T127 |
| NFR-2 | `check-bench-budgets.py` (list+render p95 27.5 ms < 50, frames ≤ 1.7 ms < 4), TUI startup p95 23 ms, RSS 14 MB (T060); `perf-replay.py` p99 2–5 ms < 16 (T061) | Linux met; CI run and macOS/Windows open |
| NFR-3 | script: `check-terminal-restore.py` ALL PASS (Linux, every gate); core: `event.rs → pool_catches_worker_panic_and_survives` | Linux met; macOS/Windows deferred to T127 |
| NFR-4 | script: `check-static.sh` on x86_64/aarch64 musl (static, 10.4/9.4 MiB); `.github/workflows/release.yml` for the four Linux targets (T063; v1.0 is Linux only) | 2 of 4 Linux targets verified; **first Release run open (T065)**; macOS/Windows targets deferred to T127 |
| A1 | core: `ui_commands.rs → future_commands_report_their_release` (`:vsplit is available in v2.0`) | Met |
| A4 | core: `ui_commands.rs → tab_number_in_explorer_goes_to_tab`; TUI status `TAB 2/2` in `smoke-tui.py` captures | Met |
| A5 | core: `update.rs → commands_typed_over_the_image_modal_run_as_effects_and_keep_the_modal` (added in T065), `cli_enter_emits_run_command_raw_line_and_filter_keeps_query` | Met |
| A6 | engine: `rm.rs → trashes_files_and_trees_through_the_backend`, `trash_fallback_{prompt,permanent,error}_*`, `force_deletes_permanently_without_prompt_or_trash`, `guards_refuse_home_cwd_and_its_ancestors_even_with_force`; README "Deleting files" | Met |
| A7 | core: `command_flow.rs → zero_one_and_many_lines_route_to_status_or_output_panel`, `very_large_results_go_to_the_output_tab` | Met |
| A8 | tui: `ui/tests.rs → preview_pane_hidden_at_99_columns_and_when_disabled` | Met |
| A9 | core: `ui_commands.rs → next_cycles_image_in_modal`, `prev_cycles_image_in_modal`, tab-context `:next`/`:prev` tests | Met |
| A10 | core: keymap binds `Alt+1..9` and the `Ctrl+1..9` alias (`shortcuts.rs → every_binding_and_chord_is_in_the_catalogue`); `update.rs → tab_wraparound_alt_9_and_tab_number`; desktop: `input.rs → ctrl_and_alt_chords_come_from_key_events` | Met |
| A11 | engine: `disk.rs → dd_copies_a_whole_file_and_journals_the_new_output`, `dd_skip_count_and_partial_blocks_are_byte_exact`, `dd_seek_keeps_the_prefix_and_truncates_after_the_data` | Met |
| A12 | `cargo tree --workspace -e normal -i tokio`: nothing to print | Met |
| A13 | core: `ui_commands.rs → tab_file_and_tabnew_follow_fr_1_2b_in_every_context` | Met |
| A14 | `:mark` is v1.5 (T070); `:bookmark`/`:jump` are v1.5 (T092) | Deferred to v1.5 |
| A16 | render: `code_golden.rs → csv_and_tsv_render_as_numbered_text`, `data_json` | Met |
| A17 | Pan keys are v1.5 (T081; ui-layout-and-state.md marks them v1.5); zoom shipped in v1.0 | Deferred to v1.5 |
| A18 | platform: `dirs.rs → default_config_path_{linux,macos,windows}` | Met |

Gaps: none without an owner. The open rows need a first push for the CI, Bench and Release workflows (T065). macOS and Windows are out of v1.0 (PO, 2026-12-25) and move to T127.
