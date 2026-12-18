# [T004] Test & bench harness and fixture tree

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T004-test-harness-and-fixtures
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 0: Bootstrap)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/insta, docs.rs/assert_fs, docs.rs/proptest, docs.rs/criterion
- **Local Specs & ADRs:** .project-info/specs/quality-and-nfr.md; .project-info/adr/0013-testing-strategy.md
- **Depends on:** T002
- **Status:** Backlog

## Objective
Wire in the testing toolchain from adr/0013 and create the fixture assets every later task will reuse: a small sample tree,
a generator for a 10k-entry directory, document fixtures (md/html/pdf/code) and images (one per supported format).

## Acceptance Criteria
- [ ] Dev-dependencies `insta`, `tempfile`, `assert_fs`, `proptest` and `criterion` are added to the workspace and compile
- [ ] `tests/fixtures/` holds: tree/ (nested dirs, dotfiles, symlink, unicode names, spaces), docs/ (README.md with table/code/tasklist, page.html, sample.pdf of 3+ pages, main.rs, script.py), images/ (png/jpg/gif/webp/bmp ≤ 50 KB each)
- [ ] `clifexp-platform` exposes `#[cfg(test)]`/`test-support` helpers: `make_large_dir(n)` and `fixture_path(name)`
- [ ] One sample insta snapshot test and one criterion bench run successfully
- [ ] Fixture licenses are noted (self-made or public domain)

## Implementation Steps
- [ ] Add dev-dependencies at the workspace level
- [ ] Create the fixture files; generate the PDF fixture with a reproducible tool and record how in fixtures/README.md
- [ ] Add the `test-support` feature helpers
- [ ] Add `benches/smoke.rs` and a snapshot smoke test; run them

## Session Notes & Progress Ledger
_No sessions yet._
