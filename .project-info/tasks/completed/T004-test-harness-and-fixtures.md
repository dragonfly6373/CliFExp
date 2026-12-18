# [T004] Test & bench harness and fixture tree

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T004-test-harness-and-fixtures
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 0: Bootstrap)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/insta, docs.rs/assert_fs, docs.rs/proptest, docs.rs/criterion
- **Local Specs & ADRs:** .project-info/specs/quality-and-nfr.md; .project-info/adr/0013-testing-strategy.md
- **Depends on:** T002
- **Status:** Completed (approved by user 2026-12-18)

## Objective
Wire in the testing toolchain from adr/0013 and create the fixture assets every later task will reuse: a small sample tree,
a generator for a 10k-entry directory, document fixtures (md/html/pdf/code) and images (one per supported format).

## Acceptance Criteria
- [x] Dev-dependencies `insta`, `tempfile`, `assert_fs`, `proptest` and `criterion` are added to the workspace and compile
- [x] `tests/fixtures/` holds: tree/ (nested dirs, dotfiles, symlink, unicode names, spaces), docs/ (README.md with table/code/tasklist, page.html, sample.pdf of 3+ pages, main.rs, script.py), images/ (png/jpg/gif/webp/bmp ≤ 50 KB each)
- [x] `clifexp-platform` exposes `#[cfg(test)]`/`test-support` helpers: `make_large_dir(n)` and `fixture_path(name)`
- [x] One sample insta snapshot test and one criterion bench run successfully
- [x] Fixture licenses are noted (self-made or public domain)

## Implementation Steps
- [x] Add dev-dependencies at the workspace level
- [x] Create the fixture files; generate the PDF fixture with a reproducible tool and record how in fixtures/README.md
- [x] Add the `test-support` feature helpers
- [x] Add `benches/smoke.rs` and a snapshot smoke test; run them

## Session Notes & Progress Ledger
### 2026-12-18 (Session 1)
- **Verified:**
  - `cargo test --workspace --all-features --locked`: 12 passed. Platform `test_support`: 7, including a proptest (16 cases, n < 300).
    Bin: 4 unit tests plus 1 insta snapshot (`tests/snapshots/cli__help_output.snap`, accepted after review).
    `cargo test --workspace --locked` (no features) passes the same way.
  - `cargo clippy --workspace --all-targets [--all-features] --locked -- -D warnings` clean. `cargo fmt --all --check` clean.
    `scripts/check-dep-direction.sh` ok. `cargo deny check`: all ok (same 3 known warnings as T003, no new license).
  - `cargo bench -p clifexp-platform --features test-support -- --warm-up-time 1 --measurement-time 3`
    → `list_10k_read_dir_metadata_sort` 16.8–17.9 ms (debug-profile deps are not used: bench profile = release; Linux, warm cache).
  - `cargo package --workspace --allow-dirty` still verify-builds all 4 crates.
  - Fixtures: `tools/generate.py` run twice gives identical sha256 for all binary fixtures. `pdfinfo` → 3 pages, PDF 1.4, no errors.
    `pdftotext` returns the text in order, including the escaped `( ) \`. `file`: PNG 320×200 RGBA, JPEG 200×320, GIF 160×120 (3 frames per `magick identify`),
    WebP 256×256, BMP 96×64. Largest is 18.5 KB (BMP). Symlinks are committed as git mode 120000.
- **KB Consulted:** none (no EvolusKB coverage). `cargo info` for versions: insta 1.49.0, tempfile 3.27.0, assert_fs 1.1.4, proptest 1.12.0, criterion 0.8.2, predicates 3.1.4.
- **Changes:**
  - `Cargo.toml`: test/bench crates in `[workspace.dependencies]`. `criterion` uses `default-features = false, features = ["cargo_bench_support"]` (no plotters/rayon; T060 can enable `html_reports`).
  - `clifexp-platform`: feature `test-support = ["dep:tempfile"]`. Module `test_support` (`cfg(any(test, feature = "test-support"))`) with
    `fixtures_root()`, `fixture_path(name)` (panics on a missing fixture), `make_large_dir(n)` (deterministic: 10% dirs, 4% dotfiles, 8 extensions, sizes `i % 4096`) and `large_dir_entry_name(i)`.
    `benches/smoke.rs` (`required-features = ["test-support"]`). `[lib] bench = false`.
  - `clifexp`: `tests/cli.rs` (insta snapshot of `--help`), dev-dep `insta`. `cli.rs` sets `bin_name = "clifexp"`.
  - `tests/fixtures/` (tree/, docs/, images/, tools/generate.py, README.md with contents, regeneration steps and license). Root `.gitattributes`.
- **Decisions and deviations:**
  - The bench lives in `crates/clifexp-platform/benches/smoke.rs`, not root `benches/`. The root is a virtual workspace, and benches must belong to a package.
    specs/architecture.md §1 still shows `benches/` at the root; T060 should put the real benches in the crates that own the code.
  - `predicates` was added (not in the AC list). assert_fs's path assertions need it as a direct dependency.
  - `bin_name = "clifexp"`: clap otherwise takes argv[0], so Windows would show `clifexp.exe` in usage and the snapshot would fail on Windows CI.
  - `.gitattributes`: `* text=auto eol=lf` and `tests/fixtures/** -text`, so Windows checkouts (autocrlf) don't change fixtures or snapshots.
  - Images are generated with Pillow (not stdlib) because JPEG/WebP need encoders. They are reproducible for a given Pillow version. The PDF is stdlib-only and byte-for-byte reproducible.
  - No fixture with Windows-invalid names. Those cases must be created in temp dirs by the tests that need them (noted in fixtures/README.md).
- **Next:** the user reviews T004. Then T005 static-linking spike.
