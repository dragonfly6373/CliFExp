# [T046] Image decode/resize worker with cache and neighbor prefetch

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 4: Floating Image Modal)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/image, docs.rs/fast_image_resize (optional)
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md; project-info/adr/0008-image-rendering-ratatui-image.md, project-info/adr/0003-concurrency-std-threads-channels.md, project-info/adr/0019-static-link-spike-results.md
- **Depends on:** T011, T045
- **Status:** Done
- **Touches:** `Cargo.toml`, `Cargo.lock`, `crates/clifexp-render/**`, `crates/clifexp-core/**`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `Effect::DecodeImage`: decode (png/jpeg/gif first frame/webp/bmp), enforce the 50 MP guard, downscale to the modal pixel size, and produce a
ready-to-render protocol state on the worker. Keep an LRU cache of 8 entries keyed by (path, mtime, target size) and prefetch the i±1 neighbors.

## Acceptance Criteria
- [x] Decoding a 24 MP JPEG fixture and resizing it to 1600×900 takes < 250 ms in release (bench). The UI keeps responding meanwhile (a test sends key events during decode)
- [x] Corrupt image → the modal shows an error body, not a crash. The 50 MP guard has a test
- [x] Cache hits on n→p→n (counter test). Prefetch requests are cancelled or ignored when stale
- [x] `image = 0.25` with `default-features = false` and only the png/jpeg/gif/webp/bmp decoders (adr/0019 §1)

## Implementation Steps
- [x] Restrict the `image` crate features
- [x] Implement the decode and resize pipeline (consider `fast_image_resize` if `image`'s resize exceeds the budget)
- [x] LRU cache plus prefetch
- [x] Bench and tests

## Design decision (2026-12-24)
The user chose "Shared RGBA": decoding, the 50 MP guard, fitting, the LRU cache and prefetch are UI-agnostic (`clifexp-render` + `clifexp-core`).
The worker hands both frontends `Arc<DecodedImage>` (RGBA8). Building the egui texture or the ratatui-image protocol state moves to T047.

## Session Notes & Progress Ledger
### 2026-12-24 (Session 1)
- **Verified:**
  - `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --all-features --locked`
    (all 28 test binaries green) and `scripts/check-dep-direction.sh` pass. `cargo deny check licenses bans sources` passes.
  - Bench `cargo bench -p clifexp-render --bench image_decode`: 24 MP JPEG (6000×4000, generated in memory) to fit 1600×900 takes
    [175 ms 183 ms 191 ms] in release. Before the zune-jpeg fast path: about 402 ms (decode 218 ms + thumbnail 199 ms).
  - New tests:
    - `clifexp_render::image_decode` (11): every format, fitting, JPEG scale choice, corrupt and unknown data, and the 50 MP guard on a crafted 10000×6000 BMP header.
    - `clifexp_core::image` (11): LRU order and capacity, the target in the key, n→p→n hit counter (2 decodes, 2 hits), prefetch with no events,
      cancelled decode and prefetch, errors not cached, an mtime change re-decodes, and keys handled while a decode is blocked on the pool
      (its late result dropped).
    - `state::update` (6): stale and current results, the error body, decode plus prefetch effects, cycling, and viewport refit.
- **KB Consulted:** none applicable. Upstream sources: image 0.25.10 (`ImageReader::into_decoder`, `thumbnail_exact`), zune-jpeg 0.5.17 (`jpeg_set_scale`).
- **Changes:**
  - Workspace adds `image` (adr/0019 pin) and `zune-jpeg = 0.5.17` (already in the graph through `image`; pure Rust). The lock adds only gif, image-webp and color_quant.
  - New `crates/clifexp-render/src/image_decode.rs` and `benches/image_decode.rs`, and new `crates/clifexp-core/src/image.rs`.
  - Effect and event variants, `EffectRuntime` registration with its decode/prefetch cancel tokens, and `ImageModalState.decoded`/`error`, `AppState.image_target`.
  - Specs: previews-and-renderers.md §2.2 and architecture.md §3.
- **Deviations:** the "ready-to-render protocol state" moved to T047 (design decision above). Decode errors now go to the modal body instead of the status line.
- **Next:** T047. The frontends render `decoded` and report `ImageViewport`.
