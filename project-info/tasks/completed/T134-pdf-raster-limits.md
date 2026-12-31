# [T134] PDF raster limits: texture limit and a real memory bound

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Sonnet 5.5)
- **Branch:** dev/desktop-shell-v1.1
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.6)
- **Canonical KB Docs:** EvolusKB: none applicable
- **Local Specs & ADRs:** project-info/INSTRUCTIONS.md, project-info/adr/0027 (unchanged),
  project-info/specs/previews-and-renderers.md (PDF page rasterizer, Desktop and TUI Page view)
- **Depends on:** T133
- **Status:** Completed (2026-12-31, user approved)
- **Touches:** `crates/clifexp-render/src/pdf_raster.rs`, `crates/clifexp-core/src/{pdf_raster.rs,preview.rs,runtime.rs,event.rs}`,
  `crates/clifexp-core/src/state/{pdf_view.rs,doc_hosts.rs,update.rs,types.rs}`, `crates/clifexp-core/tests/pdf_memory.rs`,
  `crates/clifexp/src/ui/{pdf_page_view.rs,preview.rs,central.rs,mod.rs}`, `project-info/{specs,plans,tasks}/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
No PDF raster larger than the real texture limit of its viewport is ever uploaded, and the bytes of all live PDF bitmaps (worker
cache, windows, tabs, thumbnails, preview pane) are counted once against the 256 MB (desktop) / 64 MB (TUI) budget, with the exact
bound written in the spec.

## Acceptance Criteria
- [x] The viewport's `max_texture_side` reaches the raster scale (windows: `DocWindowPdfViewport`, thumbnails:
      `RenderPdfThumbnails.max_side`, preview pane: `PreviewTextureLimit` / `LoadPreview.pdf_max_side`); a capped page is up to date and is not requested again
- [x] `upload_rendered` reduces an oversized bitmap (box filter, aspect kept) and shows `Page N is too large to show` for a malformed one; it never reaches egui's assertion
- [x] One page or thumbnail is at most a quarter of the budget, by a lower scale (same on-screen size); the worker enforces it too
- [x] The cache counts every live bitmap once (worker entries, bitmaps views / preview / events still hold) and evicts only what nobody else holds
- [x] Views keep the visible pages ±1 and the thumbnails near the visible range; scrolling in the band does not re-render or blank a page; a zoom change keeps the old bitmap until the new one arrives
- [x] Textures of dropped pages are released; the preview texture is cleared when the pane shows no PDF page
- [x] The spec states the exact bound, the case where visible pages exceed the budget, and that GPU copies are outside the budget

## Implementation Steps
- [x] Tests written first (`clifexp-core/tests/pdf_memory.rs`, `pdf_page_view.rs` tests) and run on the unchanged code (see ledger)
- [x] `RenderedPage::fitted` in `clifexp-render`; `RasterLimits` and `clamped_scale_milli(size, scale, limits)` in `clifexp-core`
- [x] `PdfPageCache` live-byte accounting (`live_bytes`, `track_page`, `trim`), `Effect::TrimPdfCache`, handler page cap
- [x] `PdfViewState` limits, retention (`PDF_PREFETCH_PAGES`, `PDF_THUMB_KEEP_MARGIN`), prune before each request
- [x] Desktop UI: limit reporting, guarded upload, texture release
- [x] Spec `previews-and-renderers.md`, plan line (unticked), gates

## Session Notes & Progress Ledger
### 2026-12-31 (Session 1)
- **Findings confirmed in the code before building:**
  - `upload_rendered` (`ui/pdf_page_view.rs`) passed any size to `Context::load_texture`; egui 0.38.1 `context.rs:2841` has a
    `debug_assert!` and `egui_glow` `painter.rs:559` an `assert!` on `max_texture_side`, so a release build panics. The preview pane
    (width up to 2048 px, a letter page is 2048 × 2650) and thumbnails of tall pages could exceed 2048 even with small zoom.
  - `PdfPageCache` counted only its own entries; `PdfViewState` kept `KEEP_PAGE_MARGIN = 4` pages on each side and thumbnails forever.
  - Limit per viewport: `InputState::max_texture_side` is per viewport and defaults to 2048 (`input_state/mod.rs:350`); eframe's glow
    integration gives the root and every child viewport the painter's `GL_MAX_TEXTURE_SIZE` in its first `RawInput`
    (`glow_integration.rs:343`, `:1423`; `egui_glow/winit.rs:45`), so a document window sees the real value on its first frame.
- **Tests first, run on the old code** (a copy of HEAD under `target/old-wt`, tests adapted only where the new API did not exist:
  the viewport event without the new field, `set_texture_limit` as a no-op):
  - Failed before: `long_scroll_at_high_zoom_keeps_live_bytes_within_the_budget` (live 4 480 000 > 3 840 000),
    `a_page_larger_than_a_quarter_of_the_budget_is_rendered_smaller_and_not_requested_again` (640 000-byte bitmap),
    `several_windows_together_stay_within_the_budget` (3 040 000 > 3 000 000),
    `a_document_with_many_thumbnails_keeps_only_those_near_the_visible_range` (26 thumbnails held),
    `the_tui_budget_bounds_a_single_page_view_while_paging_through_a_document` (720 000 > 600 000),
    `a_texture_limit_caps_the_raster_scale_without_changing_the_page_layout` (8000 px on a 2048 px limit),
    `oversized_pages_are_reduced_to_the_texture_limit_through_every_upload_path` (egui panic: 3000x200 on a 2048 limit; 2048, 4096 limits).
  - Passed before and after (guards): `a_zoom_change_keeps_showing_the_old_bitmap_until_the_new_one_arrives`,
    `scrolling_back_and_forth_within_the_prefetch_band_neither_rerenders_nor_blanks_pages`,
    `visible_pages_survive_budget_pressure_and_nothing_else_is_kept`, `a_page_within_the_limit_is_uploaded_unchanged`,
    `textures_of_pages_a_view_dropped_are_released`.
  - Written after the fix (the API did not exist on the old code): cache unit tests (held entries are not counted as freed,
    release stays counted, oversized and preview bitmaps), `clamped_scale_*`, `RenderedPage::fitted`, `pdf_first_page_peek_*`,
    `the_preview_handler_counts_its_page_*`, `preview_texture_limit_*`, `desktop_window_viewport_event_carries_the_texture_limit_*`,
    `the_canvas_reports_the_texture_limit_of_the_viewport_*`.
  - The memory tests measure live bytes with their own oracle (a `Weak` to every delivered bitmap, deduplicated by allocation), not
    with the cache's counters, and use a fake raster backend with budgets of 0.1–6 MB.
- **Design:** see `previews-and-renderers.md` ("Texture limit and memory bound"). Chosen as suggested; one addition: `Effect::TrimPdfCache`,
  sent when a view replaced or dropped a bitmap, because the cache cannot see releases (a bitmap released after the last insert would
  otherwise stay above the budget until the next render request). Views are pruned before every render request so the old band does
  not stay pinned while the new one is inserted.
- **Verification:** `cargo fmt --all --check` clean; `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
  clean; `cargo test --workspace --all-features --locked` exit 0, 950 passed, 0 failed, 1 ignored (925 before the task);
  `scripts/check-dep-direction.sh`: `dependency direction ok (adr/0002, adr/0020)`; `python3 -I scripts/check-links.py`:
  `12 links in 5 files, 2 external (not fetched): ok`. No golden snapshot changed.
- **Not covered / assumed:**
  - No run in a real eframe window, on a 2048 / 4096 GPU or in a software renderer: the per-viewport limit and its first-frame value
    come from reading egui / eframe 0.38.1 and from headless `Context` passes with `RawInput.max_texture_side` set.
  - The bound counts bitmaps, not the encoded PDF, open documents, render buffers in flight (about 3 × one page cap per concurrent
    render) or the terminal-image encoders' copies. GPU textures are outside the budget (spec).
  - With several windows of large pages the total is the bytes they hold (spec), not the budget. (Releases on close, tab close,
    prune-only scrolls and late deliveries were fixed in the 2026-12-31 follow-up below.)
  - Thumbnail scale changes (limit reported after the first thumbnails) do not re-render thumbnails already held; the upload guard
    reduces them.
  - The TUI image encoders were not re-measured (no RSS or `perf-replay` run); only the budget logic is tested.
- **Other defects seen, not fixed:**
  - `crates/clifexp/src/ui/image_modal.rs:184-188` (`upload`) has the same texture problem for images: decode targets go up to 8192 px
    (`update.rs` test `zoomed_decodes_stay_within_the_texture_limit` expects 8192 × 4096) and `load_texture` receives them unchecked.
    The image window path shares `upload`.
  - `crates/clifexp/src/ui/pdf_page_view.rs` `PdfWindowTextures` keys textures by `Arc::as_ptr(..) as usize`; a freed bitmap's address
    can be reused by another bitmap of the same page, which would keep a stale texture.
  - `crates/clifexp/src/ui/doc_window.rs:206`: `show_canvas` (which prunes textures) only runs in Page mode, so switching a PDF window
    to Text view keeps its GPU textures until it returns to Page view.
  - `crates/clifexp-core/src/state/doc_hosts.rs` `request_pdf_pages`: every scroll event re-requests all still-missing pages although a
    batch is in flight (the runtime cancels the previous batch), so a long fast scroll restarts the batch repeatedly.
- **Next:** user review; then move the file to `completed/` and tick the plan line.

### 2026-12-31 (Session 2, follow-up: trim on every release)
- **Gap (orchestrator review of 2e44bd2):** `TrimPdfCache` was sent only when `accept_page` replaced or pruned a bitmap, so
  window close, `CloseTab` (event and action), `:tabclose`, a prune-only scroll (empty request list), leaving the thumbnails list and
  a page delivered to a closed view left unheld entries in the LRU above the budget until some later PDF request.
- **Tests first, run on 2e44bd2 (all four failed):** `closing_windows_that_held_the_cache_over_budget_frees_it_without_another_pdf_request`
  (live 580 800 > 200 000), `closing_tui_tabs_by_event_and_by_action_frees_the_cache_without_another_pdf_request`
  (86 400 > 60 000), `a_scroll_that_only_prunes_pages_still_trims_the_cache` (242 000 > 200 000),
  `a_page_delivered_to_a_view_closed_meanwhile_does_not_leave_the_cache_over_budget` (242 000 > 200 000). None calls trim itself;
  they only dispatch events and run the effects `update()` returns. The unit test
  `leaving_the_thumbnails_list_and_closing_a_pdf_tab_ask_the_worker_to_trim_the_cache` (state/update.rs) was added with the fix
  and not run on the old code (the old code has no code path that could send the effect there).
- **Fix, one central place:** `update()` snapshots the bitmaps held by all windows and tabs (`doc_hosts::held_pdf_bitmaps`) before and
  after every event and appends `Effect::TrimPdfCache` when a bitmap left the set (not when nothing was released, not per tick);
  `pdf_page_rendered` also sends it when the host is gone or the delivery is stale. The preview pane's bitmap is tracked by weak
  reference in the cache and frees itself; Page to Text keeps the bitmaps (no release); the window registry has no
  replace-on-open path (it refuses at the limit).
- **Spec:** the eviction and bound paragraphs of "Texture limit and memory bound" corrected.
- **Not covered:** the `:tabclose` command line itself is not driven by a test (it goes through `update()` like the other close paths).
- **Closed (2026-12-31):** the user approved T134; moved to `project-info/tasks/completed/` and ticked in
  `project-info/plans/v1.1-desktop-shell.md`. The orchestrator reran the full gate: 955 tests passed, static TUI 13.80 MiB.
