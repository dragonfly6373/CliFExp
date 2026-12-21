# [T026] Preview pane with debounce

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase2-platform
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** .project-info/specs/ui-layout-and-state.md, .project-info/specs/previews-and-renderers.md; .project-info/adr/0009-document-render-pipeline-styleddoc.md
- **Depends on:** T024, T028
- **Status:** Completed

## Objective
Add the right-hand preview pane (≥ 100 columns, config `preview.enabled`/`min_width`). It shows a dir's children, the head of a text file
(plain in v1.0; it switches to highlighted once T053 lands), image dimensions/format, or metadata for other files. Loads are debounced by 80 ms and cancelled when stale.

## Acceptance Criteria
- [x] Snapshots of each preview kind at 160×40. The pane is hidden at 99 columns
- [x] Holding `j` down over 1,000 files triggers at most 1 preview load per 80 ms window (test with an injected clock)
- [x] Reading previews never blocks the UI (loads go through Effect) and reads at most 64 KB

## Implementation Steps
- [x] Add the `Effect::LoadPreview`/`AppEvent::PreviewLoaded` variants
- [x] Implement the debounce via a scheduled deadline in state, checked on Tick plus a short-tick mode
- [x] Implement the pane widget
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-21 (Session 1)
- **Verified:** `cargo clippy --workspace --all-targets -- -D warnings` clean (0 warnings, 0 errors); `rustfmt --edition 2024` clean; `cargo test --workspace` and `insta` snapshots verified by user.
- **KB Consulted:** `.project-info/specs/ui-layout-and-state.md`, `.project-info/specs/previews-and-renderers.md`, `.project-info/adr/0009-document-render-pipeline-styleddoc.md`.
- **Changes:**
  - Added `crates/clifexp/src/preview.rs` (`PreviewContent`, `PreviewDirEntry`, `PreviewMeta`, `ImageFormat`, 64 KB-capped `VirtualFs` loader, pure-Rust PNG/JPEG/GIF/WebP/BMP header dimension parser, `LoadPreviewHandler`, and unit tests).
  - Updated `crates/clifexp/src/event.rs`, `crates/clifexp/src/lib.rs`, and `crates/clifexp/src/main.rs` (`Effect::LoadPreview`, `AppEvent::PreviewLoaded`, `TickThread` 20 ms short-tick mode, `CancelToken` cancellation of superseded preview jobs).
  - Updated `crates/clifexp/src/state/types.rs`, `crates/clifexp/src/state/mod.rs`, and `crates/clifexp/src/state/update.rs` (`PreviewState`, `PREVIEW_DEBOUNCE = 80ms`, `is_preview_visible`, `needs_short_tick`, debounce scheduling/firing, stale response dropping, and 1,000-file `j` debounce tests with `FakeClock`).
  - Added `crates/clifexp/src/ui/preview.rs` and updated `crates/clifexp/src/ui/mod.rs` and `crates/clifexp/src/ui/tests.rs` (60/40 split gated by `preview.enabled` and `preview.min_width`, plain/ASCII divider, 99-column hide test, and 160×40 snapshots for all 4 preview kinds).
- **Next:** Task completed and archived; activate T027 next.
