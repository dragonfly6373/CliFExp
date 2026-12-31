# [T135] Images above the GPU texture limit, and the defects left open by T134

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Sonnet 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (after the v1.1.0 release; not part of it)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: egui / eframe 0.38.1 `max_texture_side`
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md (texture limit and memory bound), project-info/tasks/completed/T134-pdf-raster-limits.md (ledger, "Other defects seen, not fixed")
- **Depends on:** T134; the user's approval of the fix (not given on 2026-12-31)
- **Status:** Backlog (found in T134; documented, not fixed, in T126)
- **Touches:** `crates/clifexp/src/ui/image_modal.rs`, `crates/clifexp/src/ui/pdf_page_view.rs`, `crates/clifexp/src/ui/doc_window.rs`, `crates/clifexp-core/src/state/doc_hosts.rs`, `crates/clifexp-core/src/state/update.rs` (tests)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Fix the defects the T134 review found and left open. The first one can crash the desktop app. T126 only documents them.

## Defects (from the T134 ledger, 2026-12-31)
1. **Image above the texture limit (can crash the desktop app).** `crates/clifexp/src/ui/image_modal.rs:184-188` (`upload`) passes
   the decoded image to `load_texture` unchecked. Decode targets go up to 8192 px (`update.rs` test
   `zoomed_decodes_stay_within_the_texture_limit` expects 8192 × 4096), which is above the limit of many GPUs (2048 or 4096).
   The image window path shares `upload`.
2. **Stale PDF texture.** `PdfWindowTextures` in `crates/clifexp/src/ui/pdf_page_view.rs` keys textures by
   `Arc::as_ptr(..) as usize`. The address of a freed bitmap can be reused by another bitmap of the same page, which would
   keep a stale texture.
3. **Textures kept in Text view.** `crates/clifexp/src/ui/doc_window.rs:206`: `show_canvas` (which prunes textures) only runs in
   Page mode, so switching a PDF window to Text view keeps its GPU textures until it returns to Page view.
4. **Scroll restarts the render batch.** `crates/clifexp-core/src/state/doc_hosts.rs` `request_pdf_pages`: every scroll event
   re-requests all still-missing pages although a batch is in flight (the runtime cancels the previous batch), so a long fast
   scroll restarts the batch repeatedly.

## Acceptance Criteria
- [ ] The user approves the fix
- [ ] An image larger than the viewport's texture limit is shown (reduced to fit) in the modal, the gallery thumbnails and image windows, with no panic; a test with `max_texture_side` set below the image size
- [ ] Each of defects 2–4 has a failing test first, then a fix, or the user records that it is accepted as is
- [ ] The README known-issue line for defect 1 is removed

## Implementation Steps
- [ ] Reproduce defect 1 in a test (headless `Context` with `RawInput.max_texture_side`)
- [ ] Fix `upload` (reduce or refuse above the limit), shared by modal, thumbnails and windows
- [ ] Defects 2–4, one test each
- [ ] Remove the README line

## Session Notes & Progress Ledger
_No sessions yet._
