# [T028] File-type classification and open dispatch

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase2-platform
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/infer, docs.rs/syntect (SyntaxSet::find_syntax_for_file)
- **Local Specs & ADRs:** .project-info/specs/previews-and-renderers.md; —
- **Depends on:** T022
- **Status:** Completed

## Objective
Implement `classify(path) -> OpenTarget` per previews-and-renderers.md §1 (extension first, then content sniff and text heuristic) and
the `open(entry)` dispatch: directory → cd, image → modal, document → tab, archive/data/binary → v1.0 fallback behavior. Include the size guards.

## Acceptance Criteria
- [x] Table tests over the fixtures and synthetic files (no extension + shebang, UTF-16 BOM, NUL bytes, uppercase extensions)
- [x] Archive/data files show the v1.0 fallback message or code view, as in the spec
- [x] Sniffing reads at most 8 KB

## Implementation Steps
- [x] Implement classify in `clifexp-render::classify`
- [x] Implement dispatch in update() emitting the right Effect or overlay
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-21 (Session 1)
- **Verified:** `cargo clippy --workspace --all-targets -- -D warnings` passed cleanly; `cargo test --workspace` passed (154 passed, 0 failed: `clifexp` 98+6+3, `clifexp-platform` 42, `clifexp-render` 5).
- **KB Consulted:** `.project-info/specs/previews-and-renderers.md` §1, `.project-info/adr/0019-static-link-spike-results.md`.
- **Changes:**
  - Added `infer = "0.19"` and `syntect = { version = "5.3", default-features = false, features = ["default-fancy"] }` to workspace `Cargo.toml` and `crates/clifexp-render/Cargo.toml`.
  - Created `crates/clifexp-render/src/classify.rs` (`OpenTarget`, `DataKind`, `ArchiveKind`, `classify_by_extension`, `classify_bytes`, `classify`, `classify_with_vfs`, `check_image_size_guard`, `is_text_truncated`, `parse_image_header`, `read_image_dimensions_with_vfs`, and table/synthetic/8 KB-cap/size-guard tests).
  - Deduplicated `ImageFormat` and `parse_image_header` in `crates/clifexp/src/preview.rs` via re-export from `clifexp_render::classify`.
  - Added `Effect::ClassifyOpen`, `AppEvent::OpenClassified`, and `ClassifyOpenHandler` in `crates/clifexp/src/event.rs` and wired it in `crates/clifexp/src/main.rs`.
  - Added `DocTabState::truncated_banner` and `ExplorerState::open_req` in `crates/clifexp/src/state/types.rs`.
  - Replaced `open_dispatch_stub` with full `open_entry` / `dispatch_open_target` in `crates/clifexp/src/state/update.rs` and added dispatch unit tests.
- **Next:** Await user approval to commit on `dev/phase2-platform`, retire `T028` to `.project-info/tasks/completed/`, mark `T028` done in `v1.0-mvp.md` (completing Phase 2), and activate `T030`.
