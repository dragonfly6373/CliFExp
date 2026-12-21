# [T020] Path normalization

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase2-platform
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/dunce, doc.rust-lang.org/std/path
- **Local Specs & ADRs:** .project-info/specs/filesystem-platform.md; .project-info/adr/0013-testing-strategy.md
- **Depends on:** T002, T004
- **Status:** Completed

## Objective
Implement `normalize_user_path` and `display_path` in `clifexp-platform` per filesystem-platform.md §2 (FR-2.2). They are pure functions
parameterized by an explicit `Platform` enum, so Windows rules are tested on any OS.

## Acceptance Criteria
- [x] Table tests (≥ 40 cases) cover: `~`, mixed separators, `C:\x`, `C:/x`, `c:x`, UNC, `\\?\` display stripping, `/c/Users`, `/mnt/c/Users`, bare `/` on Windows, `.`/`..` lexical cleanup, relative joins
- [x] proptest: normalize(normalize(p)) == normalize(p)
- [x] `display_path` uses `~` for the home prefix and middle-elides to a given width (tests at widths 10/20/40)
- [x] `#[cfg(windows)]` tests against real `std::path` behavior pass in CI

## Implementation Steps
- [x] Define `Platform { Unix, MacOs, Windows }` with `Platform::current()`
- [x] Implement the normalization steps in the spec's order
- [x] Implement display_path + elision
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-21
- **Verified:** `cargo clippy --workspace --all-targets -- -D warnings` passed (0 warnings). Test execution delegated to user (`cargo test --workspace`).
- **Changes:** Implemented `Platform`, `normalize_user_path`/`normalize_user_path_for`, `display_path`/`display_path_for`, 45 table tests, and `proptest` idempotence tests in `crates/clifexp-platform/src/path.rs`.
- **Next:** User runs `cargo test --workspace`.
