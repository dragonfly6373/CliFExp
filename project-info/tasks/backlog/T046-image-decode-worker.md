# [T046] Image decode/resize worker with cache and neighbor prefetch

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T046-image-decode-worker
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 4: Floating Image Modal)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/image, docs.rs/fast_image_resize (optional)
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md; project-info/adr/0008-image-rendering-ratatui-image.md, project-info/adr/0003-concurrency-std-threads-channels.md, project-info/adr/0019-static-link-spike-results.md
- **Depends on:** T011, T045
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `Effect::DecodeImage`: decode (png/jpeg/gif first frame/webp/bmp), enforce the 50 MP guard, downscale to the modal pixel size, and produce a
ready-to-render protocol state on the worker. Keep an LRU cache of 8 entries keyed by (path, mtime, target size) and prefetch the i±1 neighbors.

## Acceptance Criteria
- [ ] Decoding a 24 MP JPEG fixture and resizing it to 1600×900 takes < 250 ms in release (bench). The UI keeps responding meanwhile (a test sends key events during decode)
- [ ] Corrupt image → the modal shows an error body, not a crash. The 50 MP guard has a test
- [ ] Cache hits on n→p→n (counter test). Prefetch requests are cancelled or ignored when stale
- [ ] `image = 0.25` with `default-features = false` and only the png/jpeg/gif/webp/bmp decoders (adr/0019 §1)

## Implementation Steps
- [ ] Restrict the `image` crate features
- [ ] Implement the decode and resize pipeline (consider `fast_image_resize` if `image`'s resize exceeds the budget)
- [ ] LRU cache plus prefetch
- [ ] Bench and tests

## Session Notes & Progress Ledger
_No sessions yet._
