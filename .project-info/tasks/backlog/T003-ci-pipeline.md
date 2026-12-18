# [T003] CI pipeline on three OSes: fmt, clippy, test, cargo-deny

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T003-ci-pipeline
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 0: Bootstrap)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.github.com/actions, embarkstudios.github.io/cargo-deny
- **Local Specs & ADRs:** .project-info/specs/quality-and-nfr.md; .project-info/adr/0011-static-binary-dependency-policy.md, .project-info/adr/0013-testing-strategy.md
- **Depends on:** T002
- **Status:** Backlog

## Objective
Add a GitHub Actions workflow that runs on push and PR across ubuntu-latest, macos-latest and windows-latest:
`cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace` and `cargo deny check`.
Requires a remote repository; if none exists yet, write the workflow and verify it locally with `act` or defer the first run.

## Acceptance Criteria
- [ ] `.github/workflows/ci.yml` exists with the 3-OS matrix and `Swatinem/rust-cache`
- [ ] `deny.toml` has a license allowlist compatible with `MIT OR Apache-2.0` (MIT, Apache-2.0, BSD-2/3, ISC, Zlib, Unicode-3.0, MPL-2.0), a scoped exception for `libgit2-sys` (GPL-2.0 WITH GCC-exception-2.0), and bans `openssl-sys` and `onig_sys`
- [ ] The first CI run is green on all 3 OSes (or Session Notes say why it is deferred: no remote yet)
- [ ] CI status badge in README

## Implementation Steps
- [ ] Write ci.yml with jobs: lint (ubuntu), test (matrix), deny (ubuntu)
- [ ] Write deny.toml; run `cargo deny check` locally
- [ ] (from T002) Add a dependency direction step (adr/0002): `cargo tree -e normal -i ratatui` and `-i crossterm` may list only `clifexp` and `ratatui-crossterm`
- [ ] (from T002) In `deny.toml`, allow the duplicate `syn` 2.x/3.x (proc-macro, build time only), or skip it in `[bans] skip`
- [ ] Ask the user for the remote repo URL before pushing (outward-facing action)
- [ ] Record the run URL in Session Notes

## Session Notes & Progress Ledger
_No sessions yet._
