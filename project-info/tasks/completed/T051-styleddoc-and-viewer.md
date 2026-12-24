# [T051] StyledDoc model and DocViewer widget

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/architecture.md, project-info/specs/previews-and-renderers.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0009-document-render-pipeline-styleddoc.md, project-info/adr/0020-desktop-gui-egui-eframe.md, project-info/adr/0023-document-preview-surfaces-and-view-modes.md
- **UI Design Reference:** project-info/ui-design/png/4_document_in_preview_pane.png, project-info/ui-design/png/6_document_window.png, project-info/ui-design/PencilDesign.epgz (pages 4–7)
- **Depends on:** T017, T043
- **Status:** Done (2026-12-24)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Define `StyledDoc` in `clifexp-render` (architecture.md §7) and build the Desktop `DocViewer` widget (`egui::text::LayoutJob`) with its `DocView` state (document, view mode, scroll anchor, search, TOC visibility). Per adr/0023 (accepted 2026-12-24) there is no floating document overlay and no document tab on the desktop: the viewer is hosted by the preview pane (a peek that follows the Explorer cursor) and by document windows (T074). The window content follows `project-info/ui-design/png/6_document_window.png`: rich body, right-hand `CONTENTS` TOC, yellow/orange search highlights, footer hints and `Line l / total · pct%`. Keep a thin `ratatui` adapter for `clifexp-tui`, where documents keep opening in tabs (adr/0023 §Decision 6).

## Acceptance Criteria
- [x] Snapshots of a synthetic StyledDoc at 100×30: top, middle, bottom, status line
- [x] Resize test: the anchor line stays the first visible line after a re-render at a different width
- [x] Plain-text renderer (a trivial StyledDoc from text) used by the Output tab
- [x] `DocView` is one value per host (pane, window, TUI tab); a window opened from the pane starts from the pane's view mode (`update()` test)
- [x] A `windows_supported` capability in core: when set (desktop), `Enter`, `:open`, `:tab <file>` and `:tabnew <file>` on a document emit an open-window intent (stubbed until T074); when unset (TUI), they open a tab as today
- [x] The desktop renders document tabs nowhere; the TUI document tab renders through the ratatui adapter
- [x] `StyledDoc` lines carry their source line (needed by T069's view-mode switch)

## Implementation Steps
- [x] Model types plus a `Debug`-dump format for golden tests
- [x] Viewer widget, scroll state and status
- [x] Resize debounce (100 ms)
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-24 (Session 1)
- **Verified:**
  - `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --all-features --locked`
    (618 tests), `scripts/check-dep-direction.sh`, `cargo build --workspace --locked` + `scripts/check-terminal-restore.py` and
    `cargo deny --locked check licenses bans sources` pass.
  - Snapshots `document_tab_{top,middle,bottom}_100x30` (synthetic 120-line StyledDoc with bold/colored headings, RGB code spans and
    italics) and `document_tab_status_line_reports_line_total_and_percent` (`Line 1/120 (22%)`, `51/120 (64%)`, `94/120 (100%)`);
    `document_tab_spans_keep_their_styles_and_drop_colors_with_no_color`; loading and error bodies.
  - Resize: `doc_view::tests::resize_keeps_the_anchor_line_first_visible` (100 → 20 → 200 columns) and
    `update::tests::resize_re_renders_after_the_debounce_and_keeps_the_anchor_line_first` (two resizes inside 100 ms give one render at
    the last width, at the deadline, on the tick).
  - `update()` tests: `enter_on_a_document_opens_a_window_from_the_pane_view_mode_when_supported` (pane in Source → window intent in
    Source, no tab), `document_tab_hosts_its_own_view_and_renders_at_the_viewport_width`,
    `document_opens_become_window_intents_when_windows_are_supported` for `:open`, `:tab`, `:tabnew` (and tabs when unset),
    `document_scroll_keys_clamp_to_the_last_full_page`, stale and failed renders; runtime `render_doc_reports_the_rendered_document_for_its_tab`.
  - Real apps (screenshots in the session scratchpad, not committed): desktop `:ls -l plans` shows the Output page through the
    DocViewer; `Enter` on `INSTRUCTIONS.md` opens no tab and shows `…/INSTRUCTIONS.md: document windows are not available yet`, with
    the preview pane unchanged. `clifexp-tui` in tmux: `Enter` on `INSTRUCTIONS.md` renders it wrapped at 100 columns
    (`Line 14/290 (13%)` after `Ctrl+D`); resizing to 60 and 120 columns re-renders (376 / 273 lines) with the same source line on top.
- **Changes:**
  - Render: `doc` (`StyledDoc`, `SLine.source_line`, `SStyle`, `SColor`, `Link`, `DocMeta`/`DocKind`, display ↔ source line mapping,
    `dump()`), `text` (plain-text renderer); `unicode-width` dependency.
  - Core: `state::DocView` / `ViewMode` / `DOC_RESIZE_DEBOUNCE`; `DocTabState { source, view }`; `PreviewState.doc` (the pane's
    view); `AppState.windows_supported`, `doc_rows()`, `doc_width()`, `next_doc_resize()`; `Effect::RenderDoc { req, path: VPath,
    width, mode }`, `Effect::OpenDocWindow`, `AppEvent::DocRendered` (replaces the unused `DocLoaded`); `doc::RenderDocHandler`
    with per-tab cancellation; document scroll keys (`j/k`, `Ctrl+D/U`, `PgDn/PgUp`, `Space`, `gg`, `G`); Output tab keeps a
    plain-text `StyledDoc`; Help tab body is a `StyledDoc` message.
  - Desktop: `ui/doc_viewer.rs` (LayoutJob mapping, xterm palette, virtualized rows) for Output and Help; `windows_supported`;
    `OpenDocWindow` shows a stub status message; status `Line l / total · pct%`; timers wake for the resize debounce.
  - TUI: `ui/doc.rs` adapter for document and Output tabs; document status `Line l/total (pct%)`.
  - Specs: architecture.md §5 (events/effects) and §7 (model, `DocView`, debounce, `windows_supported`), previews-and-renderers.md §3
    (plain-text renderer), ui-layout-and-state.md §4.
- **Deviations / edge cases:**
  - The Output tab printed its `$ command` header twice in the TUI (the callers already put it in `lines`); the Output document now
    renders `lines` as they are and `total_lines()` counts them.
  - The window-specific parts of the objective (right-hand `CONTENTS` TOC, search highlights, footer hints) need a window to host them:
    they go with T074 (window), T054 (outline/TOC) and T052 (search). This task builds the shared viewer, `DocView`, the TUI adapter
    and the desktop LayoutJob mapping used today by the Output and Help pages.
  - The preview pane keeps its plain text peek and header as built in T044/T066 (the Pencil pane header is not authoritative, PO
    2026-12-24); it only holds its `DocView` (view mode) for now. The formatted peek and the pane toolbar are T069.
  - Format renderers are not in yet, so Markdown/HTML/code/data render as plain text and PDF shows a pending message (T053–T056).
  - The 20 MB truncation banner stays in state and in the status warning; neither frontend draws it in the body.
- **Next:** T074 (document windows and the Explorer entry context menu).
