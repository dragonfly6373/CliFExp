# [T074] Open a document in a new window (desktop)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Tabs & Floating Document Preview)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: egui 0.38 `Context::show_viewport_immediate`, `ViewportBuilder`, `ViewportInfo::close_requested`, `ViewportCommand::Focus`; eframe 0.38 multi-viewport (glow); egui `multiple_viewports` example
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md §1, §2, §4, §6; project-info/specs/command-language.md (`:window`); project-info/adr/0020-desktop-gui-egui-eframe.md, project-info/adr/0023-document-preview-surfaces-and-view-modes.md (proposed)
- **Depends on:** T051, T069
- **Status:** Backlog (added at the user's request, 2026-12-24)
- **Touches:** `crates/clifexp-core/src/**`, `crates/clifexp/src/**`, `crates/clifexp-tui/src/**` (the `:window` fallback message), `project-info/specs/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
On the desktop, a document can be detached into its own OS window with the full viewer (TOC, search, Formatted/Source), so it
can be read next to the Explorer or on another monitor. The TUI falls back to a tab.

## Acceptance Criteria
- [ ] Spike first (notes in this file): an immediate viewport per document on X11, Wayland, Windows and macOS; key input read inside the viewport callback (eframe's `raw_input_hook` runs for the root viewport only); focus, close request and repaint behaviour; idle CPU 0 with two windows open
- [ ] Open from `w` in the floating preview (the overlay closes), `w` in a document tab (the document moves; the tab closes, adr/0023 §Open Questions 2), the pane's **Open in new window** button, `Ctrl+Enter` on a document in the Explorer, and `:window [file]`
- [ ] One window per document (opening it again focuses the window), at most 8 (the 9th reports `too many document windows`). Title `<file> — clifexp`. The window keeps its `DocView` (mode, scroll anchor, search, TOC) when moving between hosts
- [ ] In the window: the `DocumentPreview` keys, `v` view mode, `t` moves the document back into a tab of the main window, `r` reloads the file, `q` / `:close` / the OS close button close the window. Closing the main window closes all document windows (no extra quit prompt)
- [ ] TUI: `:window` reports `windows are desktop-only` and opens a tab; `w` and `Ctrl+Enter` are not bound there
- [ ] Tests: `update()` tests for the window registry (open, dedup, limit, move to tab and back, close all), the catalogue coverage test with the new keys and contexts. Real-window screenshots of a window next to the main window, both themes

## Implementation Steps
- [ ] Spike and notes
- [ ] Core: window registry (`Vec<DocWindow { id, view }>`), intents `OpenDocWindow`, `DocWindowClosed`, `MoveDocToTab`, `:window`
- [ ] Desktop: viewport rendering, per-viewport key translation, close and focus handling
- [ ] Specs: ui-layout-and-state.md §1/§2/§4/§6, command-language.md
- [ ] Tests, clippy, fmt, screenshots

## Session Notes & Progress Ledger
_No sessions yet._
