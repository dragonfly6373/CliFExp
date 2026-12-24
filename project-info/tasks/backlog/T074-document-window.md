# [T074] Document windows and the Explorer entry context menu (desktop)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: egui 0.38 `Context::show_viewport_immediate`, `ViewportBuilder`, `ViewportInfo::close_requested`, `ViewportCommand::Focus`, `Response::context_menu`; eframe 0.38 multi-viewport (glow); egui `multiple_viewports` example
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md §1, §2, §3, §4, §6; project-info/specs/command-language.md §5; project-info/specs/product-scope.md (FR-1.2, FR-1.2b, FR-4.1); project-info/adr/0020-desktop-gui-egui-eframe.md, project-info/adr/0023-document-preview-surfaces-and-view-modes.md
- **UI Design Reference:** project-info/ui-design/png/6_document_window.png and 7_document_window_source_view_and_menu.png (window, find bar, `⋮` menu), 5_source_view_and_file_menu.png (entry context menu)
- **Depends on:** T051
- **Status:** Backlog (added at the user's request, 2026-12-24)
- **Touches:** `crates/clifexp-core/src/**`, `crates/clifexp/src/**`, `project-info/specs/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
On the desktop, documents are read in their own OS windows, opened by a double-click, right-click → Open, `Enter`, the preview
pane's button or `:open`/`:tab <file>`. Each window has the full viewer (TOC, search, view modes once T069 lands), so a document
can be read beside the Explorer or on another monitor. Documents never open in a tab on the desktop (adr/0023 §Decision 5).

## Acceptance Criteria
- [ ] Spike first (notes in this file): an immediate viewport per document on X11, Wayland, Windows and macOS; key input read inside the viewport callback (eframe's `raw_input_hook` runs for the root viewport only); focus, close request and repaint behaviour; idle CPU 0 with two windows open
- [ ] Open a document window from a double-click in the list or grid, right-click → **Open**, `Enter` on a document, the pane's **Open in new window** button and `Open to read the rest` footer, and `:open <file>` / `:tab <file>` / `:tabnew <file>`. Images keep opening the image modal; folders keep navigating; the `:tab` error cases are unchanged
- [ ] Explorer entry context menu (list and grid): right-click selects the entry and shows **Open** and **Properties** (the T066 pinned pane). Esc and a click outside close it; the key translator passes keys through while it is open
- [ ] One window per document (opening it again focuses the window), at most 8 (the 9th reports `too many document windows`). Title `<file> — clifexp`. A window keeps its snapshot of the file until `r`
- [ ] Window keys (key context `DocumentWindow`): scrolling, `/` find bar, `n`/`N`, `t` TOC, `]`/`[` pages, `v` view mode (after T069), `r` reload, `q` / `Ctrl+W` / the OS close button close, `Esc` clears a search. `⋮` menu: Reload, Export as Text…, Copy Path, Show in Explorer, Close
- [ ] Main-window `:page`, `:export txt` and `:toc` act on the most recently focused window, or report `no document window is open`. Closing the main window closes all document windows (no extra prompt)
- [ ] The desktop shows no document tabs; the tab bar stays for the Explorer and app pages. The TUI is unchanged (documents open in tabs)
- [ ] Tests: `update()` tests for the window registry (open, dedup, limit, focus tracking, close, close all), `Enter`/`:open`/`:tab <file>` with and without `windows_supported`, and the catalogue coverage test with the new context. Real-window screenshots of the context menu and of a window next to the main window, both themes

## Implementation Steps
- [ ] Spike and notes
- [ ] Core: window registry (`Vec<DocWindow { id, view }>`, last focused), intents `OpenDocWindow`, `DocWindowFocused`, `DocWindowClosed`, `DocumentWindow` keymap
- [ ] Desktop: viewport rendering, per-viewport key translation, find bar, `⋮` menu, close and focus handling, entry context menu
- [ ] Specs: ui-layout-and-state.md §1/§2/§3/§4/§6, command-language.md §5, product-scope.md FR rows
- [ ] Tests, clippy, fmt, screenshots

## Session Notes & Progress Ledger
_No sessions yet._
