# [T054] Markdown renderer and TOC panel

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/pulldown-cmark
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0009-document-render-pipeline-styleddoc.md
- **Depends on:** T053
- **Status:** Done (2026-12-24)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement the Markdown → StyledDoc renderer per previews-and-renderers.md §3 (headings, emphasis, lists, tasklists, quotes, code fences via the T053 highlighter,
tables with box drawing and wrapping, links, image placeholders, footnotes) and the outline. Add the TOC side panel (`:toc` / `t`) with Tab focus switching and Enter-to-jump, shared with HTML.

adr/0023: the TOC panel lives in document windows on the desktop (shown when the window is at least 720 px wide, toggled with `t`) and in TUI document tabs; the preview pane has no TOC. Keep each line's source line for T069.

## Acceptance Criteria
- [x] Golden snapshots for the README fixture at widths 60, 100 and 160 (tables shrink and wrap correctly)
- [x] TOC snapshot plus update() tests for the TOC focus, `j`/`k` and Enter jump
- [x] A CommonMark spec smoke test: rendering all spec examples never panics

## Implementation Steps
- [x] Implement the event-stream renderer with a style stack
- [x] Implement the table layout algorithm
- [x] Implement the TOC panel widget and state
- [x] Goldens and tests

## Session Notes & Progress Ledger
### 2026-12-24 (Claude Code, Opus 5.5, dev/init_app)
- **Verified:**
  - Gate passed: fmt, clippy `-D warnings`, 678 tests, dep direction, terminal restore, cargo deny.
  - The README goldens at 60/100/160 columns were reviewed. Tables keep words whole, and `(clifexp-tui)` no longer splits.
  - The CommonMark smoke test renders 652 examples × 5 widths without a panic, and source lines stay monotonic.
  - TUI in tmux at 110×30 on the repo README:
    - `t` shows the panel, focuses it and re-renders the document at 77 columns.
    - `j` moves the cursor and scrolls to the heading. `Enter` jumps and returns focus; `j` then scrolls the document.
  - Desktop on X11, dark and light themes:
    - Enter on README.md opens a formatted document window.
    - `t` shows `CONTENTS` with entries indented by level, the active section strong and long titles truncated.
- **Changes:**
  - `clifexp_render::markdown`: the renderer, plus `SStyle.strike` and `code::syntax_for_token`.
  - `pulldown-cmark` 0.13.6 with default features off.
  - The core worker dispatches Markdown Formatted to the new renderer.
  - `DocView`:
    - New fields `toc_focus` and `toc_cursor`.
    - New methods `toggle_toc`, `swap_toc_focus`, `toc_select`, `active_section` and `content_width`.
    - New items `toc_columns` and `TOC_MAX_COLUMNS`.
  - New action `Action::FocusToc` (`Tab`). TOC keys are routed in `update()` while the panel is focused.
  - TUI TOC panel in `ui/doc.rs`.
  - The desktop `CONTENTS` entries truncate. Before, long titles made the panel grow wider than 240 pt, so it was clipped on the left.
  - Specs updated: previews-and-renderers §3, ui-layout keymap, architecture.
- **Deviations:**
  - TOC keyboard focus is TUI only. Desktop windows jump by click, which matches the design page.
  - `Tab`'s binding is a context remap of `:toc`, because the command toggles and the key only moves focus.
  - Emoji and other wide glyphs missing from the desktop font misalign table borders. This is carried to T062 with the ✓ tofu item.
- **Next:** T055 (HTML renderer), which reuses the Markdown styles and the TOC.
