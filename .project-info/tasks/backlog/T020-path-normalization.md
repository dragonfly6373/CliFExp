# [T020] Path normalization

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T020-path-normalization
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/dunce, doc.rust-lang.org/std/path
- **Local Specs & ADRs:** .project-info/specs/filesystem-platform.md; .project-info/adr/0013-testing-strategy.md
- **Depends on:** T002, T004
- **Status:** Backlog

## Objective
Implement `normalize_user_path` and `display_path` in `clifexp-platform` per filesystem-platform.md §2 (FR-2.2). They are pure functions
parameterized by an explicit `Platform` enum, so Windows rules are tested on any OS.

## Acceptance Criteria
- [ ] Table tests (≥ 40 cases) cover: `~`, mixed separators, `C:\x`, `C:/x`, `c:x`, UNC, `\\?\` display stripping, `/c/Users`, `/mnt/c/Users`, bare `/` on Windows, `.`/`..` lexical cleanup, relative joins
- [ ] proptest: normalize(normalize(p)) == normalize(p)
- [ ] `display_path` uses `~` for the home prefix and middle-elides to a given width (tests at widths 10/20/40)
- [ ] `#[cfg(windows)]` tests against real `std::path` behavior pass in CI

## Implementation Steps
- [ ] Define `Platform { Unix, MacOs, Windows }` with `Platform::current()`
- [ ] Implement the normalization steps in the spec's order
- [ ] Implement display_path + elision
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
