# [T052] In-document search with highlight and n/N

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/command-language.md; —
- **Depends on:** T051
- **Status:** Done (2026-12-25)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `/query` in doc tabs: smart-case literal search across line texts (spanning style boundaries), highlighting all matches and the current one in the accent style,
`n`/`N` navigation with wraparound, the `match i/n` status, and Esc to clear.

adr/0023: on the desktop, search runs in document windows through a find bar opened by `/` in the window (the main CLI is not used there); in the TUI it stays on the CLI `/` in document tabs.

## Acceptance Criteria
- [x] Tests: a match spanning two styled spans; smart case; no match → message; wraparound
- [x] Searching a 100k-line doc takes < 30 ms (bench)
- [x] Snapshot of the highlighted view

## Implementation Steps
- [x] Build a flattened text index per line, mapping char offsets to spans
- [x] Overlay the highlight in the viewer
- [x] Tests and bench

## Session Notes & Progress Ledger
### 2026-12-25 (Claude Code, Opus 5.5, dev/init_app)
- **Verified:**
  - Gate passed: fmt, clippy `-D warnings`, 707 tests, dep direction, terminal restore, cargo deny.
  - Render tests: a match spanning two styled spans, smart case, non-overlapping matches with character offsets, gutter skipped, pieces split around several hits.
  - `update()` tests: TUI `/` live search, `Enter`, `n`/`N` wraparound messages, `Esc` clears, no-match message; re-render re-runs the search; Output tab search; window find bar, `n`/`N` and `Esc`.
  - Bench (`benches/doc_search.rs`, 100k lines, release): 7.4 ms case-insensitive, 5.7 ms case-sensitive (target < 30 ms).
  - TUI snapshot of the highlighted view (all matches reversed, current black on cyan, `match 2/6`).
  - Real apps (Linux X11): TUI README tab search with `n`; desktop window find bar in dark and light, `match i/n` in the bar and footer, red `no matches`.
- **Changes:**
  - `clifexp_render::search`: `find`, `pieces`, `SearchMatch`, `Hit`; ASCII lines use a `memchr` finder (memchr added as a direct dependency; already in the graph).
  - Core `DocSearch` (query, matches, current) in `DocView` and the Output tab; `DocView::set_search` / `step_search` reveal the current match; `finish_render` re-runs the search.
  - `/` in TUI document and Output tabs searches instead of filtering the Explorer; `Esc` bound to Clear Search in document tabs; `n`/`N` and Clear Search work in TUI tabs and desktop windows.
  - TUI: highlighted lines, `match i/n` status segment, document idle hint. Desktop: highlighted window body, find-bar count, footer count.
  - Specs: previews-and-renderers (search as built, T069 note), ui-layout-and-state §6 keys, command-language §5.
- **Deviations:**
  - A match never spans a wrapped display line (search runs per display line).
  - The pane peek has no search (no find there by design, adr/0023).
  - The disk filled during the gate; the regenerable `target/debug/incremental` cache (7.7 GB) was removed to finish it.
- **Next:** T056 (PDF text extraction).
