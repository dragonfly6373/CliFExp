# [T048] Gallery navigation, filter interplay and status segment

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 4: Floating Image Modal)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/command-language.md, project-info/specs/ui-layout-and-state.md; project-info/adr/0020-desktop-gui-egui-eframe.md
- **UI Design Reference:** project-info/ui-design/png/2_image_preview.png, project-info/ui-design/PencilDesign.epgz
- **Depends on:** T047, T025, T040
- **Status:** Done
- **Touches:** `crates/clifexp-core/**`, `project-info/specs/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement the gallery over the Explorer's images (current sort, filter and hidden toggle): n/→/l and p/←/h with wraparound, `:next`/`:prev`, `/query` filtering
the gallery inside the modal, Esc moving the explorer cursor to the last viewed image, and the status segment `<file> (i/n) · W×H · protocol`.

## Acceptance Criteria
- [x] update() tests: wraparound, a gallery of a single image, filter reducing the gallery, Esc cursor sync
- [x] `:open other.png` while the modal is open replaces the image. `:open doc.md` closes the modal and opens a tab
- [x] Holding `n` across 50 images never queues more than 1 visible decode plus prefetch (stale results dropped)

## Implementation Steps
- [x] Build the gallery list from ExplorerState at modal open and keep it in sync on reload
- [x] Key and command handling
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-24 (Session 1)
- **Verified:**
  - `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --all-features --locked`
    (core 183 tests) and `scripts/check-dep-direction.sh` pass.
  - New update() tests: `gallery_is_the_visible_images_in_explorer_order_and_wraps`, `a_single_image_gallery_ignores_next_and_prev`,
    `filter_in_the_modal_narrows_the_gallery_and_esc_syncs_the_cursor`, `close_command_also_syncs_the_cursor_to_the_last_viewed_image`,
    `a_reload_keeps_the_current_image_and_drops_deleted_ones`. `:open` in the modal is covered by `open_in_modal_replaces_the_image_or_moves_a_doc_to_a_tab` (T040).
  - Runtime test `holding_next_across_fifty_images_decodes_only_the_latest_and_its_neighbors`: decoders block until released; at most `workers`
    decodes start while `n` is held, at most `workers + 3` in total, and the modal ends on image 50 with its pixels.
  - Desktop (X11): `/png` typed in the modal narrows the filmstrip to 2 images (`2 of 2`), `p` then `Esc` leaves the Explorer cursor and preview on the last viewed image.
- **Changes:**
  - `update()` runs `sync_image_gallery` after every event; `ImageModalState::listing` holds the Explorer `(filter_gen, entries_gen)` it was built from.
  - `CloseOverlay` moves the Explorer cursor to the last viewed image. `next_image`/`prev_image` return `false` for fewer than two images.
  - `EffectRuntime::with_image_handler` takes the decode handler (used by the test; `new` passes the real one).
  - The status segment `<file> (i/n) · W×H · protocol` and the `VIEWER` pill were already in place (T043/T045); the filmstrip follows the rebuilt gallery.
  - Spec: previews-and-renderers.md §2.3.
- **Deviations / edge cases:**
  - When the current image stops matching, the gallery moves to the image at the same index (clamped) instead of keeping a hidden image; with no
    match at all the current image stays alone.
- **Next:** T049 (ASCII image fallback).
