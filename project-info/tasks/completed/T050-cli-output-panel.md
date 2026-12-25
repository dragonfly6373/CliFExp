# [T050] Expandable CLI output panel with smart result actions

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: egui `Resize`/`TopBottomPanel::resizable`, `egui::Context::copy_text`, `open::that` (URLs)
- **Local Specs & ADRs:** project-info/specs/command-language.md §10, project-info/specs/ui-layout-and-state.md §1; project-info/adr/0006-command-output-routing.md, project-info/adr/0021-expandable-cli-output-panel.md
- **Depends on:** T033, T037 (`OutputLink`), T041 (CLI bar layout and popup)
- **Status:** Done (2026-12-25); OS service control follows in adr/0025 (accepted), T121, T122
- **Builder:** auto
- **Reviewer:** auto

## Objective
The command input stays a single line by default. A command with ≥ 2 lines of output opens a resizable multi-line output panel
above the input line, instead of switching to the Output tab. Result lines are interactive: copy, open link or path (file:line opens
a tab at the line, a directory is revealed in the Explorer, a URL opens in the browser), and stop or re-run the command.

## Acceptance Criteria
- [x] Default CLI bar height is one line. Multi-line results open the panel; `Esc` or collapse returns to one line, and the Explorer stays visible
- [x] Panel height is resizable (drag on desktop, keys in both frontends) and remembered for the session
- [x] update() tests: routing of 0/1/≥ 2 lines and `--help` to status line or panel; "open in tab" moves the result to the Output tab
- [x] Line actions: copy line or selection, open `OutputLink` (file:line → tab at the line, directory → Explorer), open URLs
- [x] A running command shows stop (Ctrl+C semantics), and a finished one shows re-run
- [x] Confirm with the product owner whether "start/stop service" includes OS services. If yes, write a new ADR and a follow-up task (no shell spawning). PO answered yes on 2026-12-25 (systemd units and similar): adr/0025 accepted the same day (macOS unsupported, v1.5, never elevate), backlog T121 (systemd, builtin, panel actions) and T122 (Windows SCM)
- [x] Desktop + TUI snapshots of the collapsed and expanded states

## Implementation Steps
- [x] Accept adr/0021 and update command-language.md §10 and ui-layout-and-state.md
- [x] Core: `CliState.output` (last result, scroll, height, expanded) and routing changes in `command_flow`
- [x] Typed result items (path, file:line, URL) next to `CommandOutcome.links`
- [x] Desktop panel (resizable, hover actions) and TUI panel (fixed rows, key-driven actions)
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-25 (Claude Code, Opus 5.5, dev/init_app)
- **Verified:**
  - Gate: fmt, clippy `-D warnings`, 786 tests, dep direction, terminal restore, cargo deny (see the commit's gate run).
  - Core `update()` tests: 0/1 lines go to the status line, ≥ 2 lines, `--help` and multi-line errors to the panel (the Explorer
    stays active), more than 10 000 lines to the Output tab; panel keys move the cursor without touching the Explorer, `Esc`
    clears the selection, then the search, then closes and gives keys back, `g o` / `:output` reopen or unfocus; `Enter` opens
    file:line (`OpenMode::Link`), a folder, or a web address (`Effect::OpenUrl`), `o` the address even on a linked line;
    `y`/`v`/`Y` and `:output copy [all]` fill `AppState.clipboard`; `t` moves the result (header and link lines shifted) into the
    Output tab; `r` starts the same command, warns while one runs, `Ctrl+C` cancels; `+`/`-` clamp, the TUI view shrinks by the
    panel rows and the height survives closing; desktop resize events clamp; `/` search and `n` move the cursor; browser errors
    reach the status line. The keys-vs-commands test covers the panel context. URL detection, http-only launching and the
    OSC 52 encoder (RFC 4648 vectors) have unit tests.
  - TUI snapshots: panel expanded (100×24), collapsed after `Esc` (equal to a fresh Explorer), running with a selection in
    ASCII; NO_COLOR has no colours; key resizing moves the title row.
  - Real TUI (tmux, private server, scratch config and folder, Linux): `grep -rn fn .` opened the panel above the status line
    with the Explorer visible; `y` and `v j y` put 1 and 2 lines into the tmux buffer through OSC 52; `Enter` opened `main.rs`
    in a tab and left the panel open without focus; `g o`, `/lib`, `t` moved the result to the Output tab; `o` on two URL lines
    ran the `BROWSER=true` launcher without an error (trailing `.` and `<>` dropped); `-` shrank the panel; a long
    `grep -rn … /usr` showed `running…  Ctrl+C: Stop` and `Ctrl+C` cancelled it; `r`, `Esc` and `g o` kept the height.
  - Real desktop (X11, xdotool keys only, window captures): the panel showed the result with Re-run, Copy All, Open in Tab and ×;
    `j j Enter` opened `main.rs` in a document window; `g o` refocused, `+` grew the panel; the status chip read `OUTPUT` with the
    panel hints and selection count; `o` reported `opening https://example.org/src`; `t` moved the result into the Output tab
    with the cursor kept.
- **Changes:**
  - Platform: `browser::open_url` / `is_web_url` (`webbrowser` 1.2.8, already in the graph through eframe; http(s) only).
  - Core: `state/output_panel.rs` (show, open in tab, actions, cursor, click, focus, height, copy, select, re-run), `OutputPanelState`
    and `AppState::{output_panel, clipboard, panel_rows, panel_max_rows, panel_content_rows, view_size}`, `OutputTabState::urls`,
    `OutputUrl`, `ResultTarget`, `first_url`, `has_targets`, `url_at`, `target_at`; `KeyContext::OutputPanel` with
    `OUTPUT_PANEL_BINDINGS` / `OUTPUT_PANEL_CHORDS`, the global chord `g o`, actions `TogglePanel`, `ClosePanel`, `CopyLine`,
    `CopyOutput`, `SelectLines`, `OutputToTab`, `RerunCommand`, `PanelGrow`, `PanelShrink`, `OpenInBrowser`; `:output [...]`;
    catalogue section `Command Output`; events `OutputPanelClicked`, `OutputPanelResized`, `OutputPanelFocus`, `OutputPanelClose`,
    `UrlOpened`; effect `OpenUrl` with `launch::OpenUrlHandler`; `command_flow` routes to the panel; document search, `:open` and
    `:close` follow the focused panel; `output_links` opens typed targets.
  - TUI: `ui/panel.rs`, `layout::split` with a panel area, panel CLI hint and status segments, `osc52.rs` written after each frame.
  - Desktop: `ui/output_panel.rs` (resizable bottom panel, title buttons, hover row buttons, focus on click), clipboard through
    `copy_text`, `OUTPUT` status mode and hints.
  - Specs: command-language §10, ui-layout-and-state (TUI layout row, `g o`, Output panel keys); adr/0021 accepted with an
    "As built" section; adr/0006 marked superseded in part. Help page snapshot updated.
- **Deviations:**
  - The panel state lives in `AppState.output_panel`, not `CliState.output`: it holds a whole `OutputTabState` (rendered doc,
    search, links), and `CliState` is the line editor.
  - "Selection" is a line selection (`v`, then `y`), not free text selection; the desktop paints lines itself, so egui text
    selection is not available there either.
  - `Enter` prefers the builtin's link over a web address on the same line; `o` opens the address (added after the real-app check
    showed single-file grep lines carry a file link).
  - The panel shows the last multi-line result; a 0/1-line command leaves it as it is, and while a command runs the title keeps
    the old command with `running…  Ctrl+C: Stop`.
  - Desktop "snapshots" are window captures from the real-app run (not committed); the desktop has no snapshot test harness, so
    the view model (`status_view`, `mode`) has unit tests instead.
  - OSC 52 is written by the TUI directly (a short base64 encoder, no new crate); tmux needs `set-clipboard on`. A text browser in
    `$BROWSER` would draw over the TUI.
  - OS service start/stop is not part of T050. The PO answered on 2026-12-25 that it does mean OS services (systemd units):
    adr/0025 (proposed) with backlog T121 and T122 covers it.
- **Next:** Phase 5 is complete. adr/0025 is accepted (T121, T122 in v1.5); T062 lists the manual checks.
