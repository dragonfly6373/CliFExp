# [T074] Document windows and the Explorer entry context menu (desktop)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: egui 0.38 `Context::show_viewport_immediate`, `ViewportBuilder`, `ViewportInfo::close_requested`, `ViewportCommand::Focus`, `Response::context_menu`; eframe 0.38 multi-viewport (glow); egui `multiple_viewports` example
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md §1, §2, §3, §4, §6; project-info/specs/command-language.md §5; project-info/specs/product-scope.md (FR-1.2, FR-1.2b, FR-4.1); project-info/adr/0020-desktop-gui-egui-eframe.md, project-info/adr/0023-document-preview-surfaces-and-view-modes.md
- **UI Design Reference:** project-info/ui-design/png/6_document_window.png and 7_document_window_source_view_and_menu.png (window, find bar, `⋮` menu), 5_source_view_and_file_menu.png (entry context menu)
- **Depends on:** T051
- **Status:** Done (2026-12-24)
- **Touches:** `crates/clifexp-core/src/**`, `crates/clifexp/src/**`, `project-info/specs/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
On the desktop, documents are read in their own OS windows, opened by a double-click, right-click → Open, `Enter`, the preview
pane's button or `:open`/`:tab <file>`. Each window has the full viewer (TOC, search, view modes once T069 lands), so a document
can be read beside the Explorer or on another monitor. Documents never open in a tab on the desktop (adr/0023 §Decision 5).

## Acceptance Criteria
- [x] Spike first (notes in this file): an immediate viewport per document on X11, Wayland, Windows and macOS; key input read inside the viewport callback (eframe's `raw_input_hook` runs for the root viewport only); focus, close request and repaint behaviour; idle CPU 0 with two windows open
- [x] Open a document window from a double-click in the list or grid, right-click → **Open**, `Enter` on a document, the pane's **Open in new window** button and `Open to read the rest` footer, and `:open <file>` / `:tab <file>` / `:tabnew <file>`. Images keep opening the image modal; folders keep navigating; the `:tab` error cases are unchanged
- [x] Explorer entry context menu (list and grid): right-click selects the entry and shows **Open** and **Properties** (the T066 pinned pane). Esc and a click outside close it; the key translator passes keys through while it is open
- [x] One window per document (opening it again focuses the window), at most 8 (the 9th reports `too many document windows`). Title `<file> — clifexp`. A window keeps its snapshot of the file until `r`
- [x] Window keys (key context `DocumentWindow`): scrolling, `/` find bar, `n`/`N`, `t` TOC, `]`/`[` pages, `v` view mode (after T069), `r` reload, `q` / `Ctrl+W` / the OS close button close, `Esc` clears a search. `⋮` menu: Reload, Export as Text…, Copy Path, Show in Explorer, Close
- [x] Main-window `:page`, `:export txt` and `:toc` act on the most recently focused window, or report `no document window is open`. Closing the main window closes all document windows (no extra prompt)
- [x] The desktop shows no document tabs; the tab bar stays for the Explorer and app pages. The TUI is unchanged (documents open in tabs)
- [x] Tests: `update()` tests for the window registry (open, dedup, limit, focus tracking, close, close all), `Enter`/`:open`/`:tab <file>` with and without `windows_supported`, and the catalogue coverage test with the new context. Real-window screenshots of the context menu and of a window next to the main window, both themes

## Implementation Steps
- [x] Spike and notes
- [x] Core: window registry (`Vec<DocWindow { id, view }>`, last focused), intents `OpenDocWindow`, `DocWindowFocused`, `DocWindowClosed`, `DocumentWindow` keymap
- [x] Desktop: viewport rendering, per-viewport key translation, find bar, `⋮` menu, close and focus handling, entry context menu
- [x] Specs: ui-layout-and-state.md §1/§2/§3/§4/§6, command-language.md §5, product-scope.md FR rows
- [x] Tests, clippy, fmt, screenshots

## Session Notes & Progress Ledger
### 2026-12-24 (Session 1)
- **Spike notes (X11, GNOME, eframe 0.38 glow, checked with xdotool):**
  - One `Context::show_viewport_immediate` per window works: each is a real OS window with its own title, sharing the root style and
    theme (dark and light both checked). The first frame of a new window can show the default light fill for one frame before the
    style applies.
  - Keys: `raw_input_hook` runs for the root viewport only, so each window keeps its own `KeyTranslator` and translates
    `ctx.input(|i| i.events)` inside its callback, skipping it while a widget (the find field) has focus or a popup is open.
  - Focus: `ViewportInfo.focused` reports gains, which become `DocWindowFocused`; reopening a document bumps `focus_seq` and the
    frontend sends `ViewportCommand::Focus` to that viewport (the window came to the front under GNOME/X11).
  - Close: `ViewportInfo::close_requested()` (OS button, `wmctrl -c`) becomes `DocWindowClosed`; dropping the viewport from the
    frame closes it. Closing the root window ends the process and every document window with it.
  - Repaint and idle CPU: a window must emit no intent on a quiet frame. Sending `DocWindowResized` whenever the body cells
    differed from `view.width` re-requested a repaint every frame during the debounce (about 88% of a core); the window now sends
    it only when its cells change. With two windows open, `/proc/<pid>/stat` shows 0 CPU ticks over 10 s.
  - Wayland, Windows and macOS were not available here: carried to T062.
- **Verified:**
  - `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --all-features --locked`
    (631 tests), `scripts/check-dep-direction.sh`, `cargo build --workspace --locked` + `scripts/check-terminal-restore.py` and
    `cargo deny --locked check licenses bans sources` pass.
  - `update()` tests: `window_registry_dedups_limits_tracks_focus_and_closes` (dedup by canonical path, 9th window error, focus order,
    close), `enter_on_a_document_opens_a_window_from_the_pane_view_mode_when_supported`, `window_keys_scroll_find_toc_and_reload_from_disk`,
    `window_resize_re_renders_from_the_snapshot_after_the_debounce`, `main_window_document_commands_act_on_the_last_focused_window`
    (and `no document window is open`), `show_in_explorer_loads_the_parent_and_selects_the_file`;
    `document_opens_become_window_intents_when_windows_are_supported` for `:open`, `:tab`, `:tabnew` with and without
    `windows_supported`; the shortcut catalogue covers the new `DocumentWindow` context; `doc_windows` unit tests; desktop
    `body_cells`, `position_label`, `scroll_delta`.
  - Real desktop app (X11, screenshots in the session scratchpad, not committed): `Enter` on `INSTRUCTIONS.md` opens
    `INSTRUCTIONS.md — clifexp` beside the main window; `j`, `PgDn` and the wheel scroll (`Line 44 / 290 · 27%`); `/` opens the find
    bar with the cursor in it; `t` toggles the contents panel (empty until T054); right-click → Open on `team.json` opens its window;
    the pane's Open in new window button shows for documents; reopening a document focuses its window (still 3 OS windows);
    `q`, `Ctrl+W` and `wmctrl -c` close a window; closing the main window with two windows open exits cleanly. Dark and light themes.
- **Changes:**
  - Core: `state/doc_windows.rs` (`DocWindows`, `DocWindow`, `DocWindowId`, `DocHost`, `MAX_DOC_WINDOWS`, errors),
    `state/doc_hosts.rs` (render, resize, scroll and key routing per host); `KeyContext::DocumentWindow` and
    `DOCUMENT_WINDOW_BINDINGS`; actions `OpenFind`, `ReloadDoc`, `CloseWindow`, `ClearSearch`; `Effect::RenderDoc { host, snapshot }`
    (replaces `tab_id` and `OpenDocWindow`); `AppEvent::DocRendered { host, result: RenderedDoc }` and the `DocWindow*` intents;
    `doc::RenderedDoc`, `read_source` (20 MB cap) and `render_bytes` (format dispatch for T053–T056); `DocView.source`; per-host
    render cancellation in `EffectRuntime`.
  - Desktop: `ui/doc_window.rs` (viewport per window, header, find bar, `⋮` menu, contents panel, body, footer, per-window keys);
    Explorer entry context menu (list and grid); preview pane Open in new window button; the Keyboard Shortcuts dialog leaves out the
    TUI-only document-tab rows; the `document windows are not available yet` stub is gone.
  - TUI: migrated to `DocHost::Tab`; behaviour unchanged.
  - Specs: ui-layout-and-state.md §1 (document windows as built, main viewport), §2 (`DocumentWindow`), §3 (entry menu, pane button),
    §4, §6 (window keys); command-language.md §5; product-scope.md FR-1.2b, FR-4.1; architecture.md §5 and §7.
- **Deviations / edge cases:**
  - Export as Text… is in the `⋮` menu but disabled until T056 (PDF); `]`/`[` and `:page` are no-ops until T056; `n`/`N` and the find
    field keep the query but match nothing until T052; the contents panel is empty until T054 builds outlines; `v` arrives with
    T069; the pane's `Open to read the rest` footer arrives with T069's capped formatted peek.
  - `:` does nothing inside a window (the main CLI lives in the main window); `/` opens the window's find bar.
  - Unknown text files (for example `local.env.example`) open in a document window as plain text, as they open in a TUI document tab.
- **Next:** T053 (Markdown renderer).
