# [T058] Output-tab result links (Enter opens file at line)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/command-language.md; project-info/adr/0006-command-output-routing.md
- **Depends on:** T037, T051, T053
- **Status:** Done (2026-12-25)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Make `grep`/`find` results in the Output tab actionable. The viewer gets a line cursor in link-bearing docs, and `Enter` opens the linked file in a tab (code renderer) scrolled to the line
(or reveals the path in the Explorer for directories).

adr/0023: on the desktop the linked file opens in a document window scrolled to the line (or focuses its window and scrolls); in the TUI it opens a tab as written.

## Acceptance Criteria
- [x] update() test: Enter on a `grep -n` line opens a tab with `scroll` set to that line (centered)
- [x] Enter on a `find` directory result changes the cwd and focuses the Explorer
- [x] Snapshot showing the line cursor

## Implementation Steps
- [x] Add the optional cursor mode to DocViewer when the doc has links
- [x] Implement the open-at-line plumbing (`Effect::RenderDoc` with an initial anchor)
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-25 (Claude Code, Opus 5.5, dev/init_app)
- **Verified:**
  - Gate passed: fmt, clippy `-D warnings`, 742 tests, dep direction, terminal restore, cargo deny.
  - `update()` tests: Enter on a `grep -n` line resolves with `OpenMode::Link(Some(41))`, opens a Source-mode tab and centres line 42 after the render (`scroll == 41 - rows/2`); Enter again on an open tab recentres at once; Enter on a find directory loads it and focuses the Explorer; the cursor moves with `j`/`k`/`G`/`Ctrl+u`, clamps, follows a `/` search, reports `no result on this line`, and clicks and `:open` act like keys; Output without links still scrolls; a desktop link opens a window centred on the line.
  - TUI snapshot `output_result_links_show_a_line_cursor_100x30` with a style check on the reversed cursor row.
  - Real apps (Linux X11): TUI `grep -rn` → `j` → Enter opened `search.rs` with line 45 centred; `find … -name "clifexp-*"` → `j j` → Enter moved the Explorer into `crates/clifexp-platform`. Desktop: the Output cursor highlight, `j`, Enter opened a document window centred on line 45.
- **Changes:**
  - Core: `OutputTabState.cursor`, `link_cursor`, `link_at_cursor`; new `state/output_links.rs` (cursor moves, `click`, `open_link`); `Action::OpenLink` bound to `Enter` in document tabs (`:open`); `OpenMode::Link(Option<usize>)` and `open_link_target`; `AppEvent::OutputLineClicked`; search `n`/`N` moves the cursor to the match.
  - Open at line: `DocView.target`, `go_to_source_line`, `apply_target` (after a complete render; also the worker hint); `doc_hosts::open_doc_at` / `open_tab_at` / `open_window_at`; `update::open_document` shared with `dispatch_open_target`.
  - TUI: reversed cursor row (`doc::mark_row`), `Enter: Open Result` status hint. Desktop: `doc_viewer::show_output` (cursor fill, pointer on link rows, click / double-click).
  - Specs: command-language "Result links as built (T058)", ui-layout-and-state keys table and main viewport row. The Help page lists the new key (snapshot updated).
- **Deviations:**
  - The cursor moves over every line, not only result lines; Enter on a non-result line reports it.
  - New Markdown/HTML hosts opened from a line link use Source mode (exact line, the task asks for the code renderer); existing hosts keep their mode.
  - Link paths resolve on the current Explorer backend.
  - The desktop Output page shows no `Enter` hint (the TUI status bar does).
- **Next:** T059.
