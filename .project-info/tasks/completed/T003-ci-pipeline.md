# [T003] CI pipeline on three OSes: fmt, clippy, test, cargo-deny

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T003-ci-pipeline
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 0: Bootstrap)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.github.com/actions, embarkstudios.github.io/cargo-deny
- **Local Specs & ADRs:** .project-info/specs/quality-and-nfr.md; .project-info/adr/0011-static-binary-dependency-policy.md, .project-info/adr/0013-testing-strategy.md
- **Depends on:** T002
- **Status:** Completed (approved by the user 2026-12-18; first remote CI run deferred)

## Objective
Add a GitHub Actions workflow that runs on push and PR across ubuntu-latest, macos-latest and windows-latest:
`cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace` and `cargo deny check`.
Requires a remote repository; if none exists yet, write the workflow and verify it locally with `act` or defer the first run.

## Acceptance Criteria
- [x] `.github/workflows/ci.yml` exists with the 3-OS matrix and `Swatinem/rust-cache`
- [x] `deny.toml` has a license allowlist compatible with `MIT OR Apache-2.0` (MIT, Apache-2.0, BSD-2/3, ISC, Zlib, Unicode-3.0, MPL-2.0), a scoped exception for `libgit2-sys` (GPL-2.0 WITH GCC-exception-2.0), and bans `openssl-sys` and `onig_sys`
- [x] The first CI run is green on all 3 OSes (or Session Notes say why it is deferred: no remote yet) (deferred: user decision, see 2026-12-18 notes)
- [x] CI status badge in README

## Implementation Steps
- [x] Write ci.yml with jobs: lint (ubuntu), test (matrix), deny (ubuntu)
- [x] Write deny.toml; run `cargo deny check` locally
- [x] (from T002) Add a dependency direction step (adr/0002): `cargo tree -e normal -i ratatui` and `-i crossterm` may list only `clifexp` and `ratatui-crossterm`
- [x] (from T002) In `deny.toml`, allow the duplicate `syn` 2.x/3.x (proc-macro, build time only), or skip it in `[bans] skip`
- [x] Ask the user for the remote repo URL before pushing (outward-facing action) (asked: the user decided not to push)
- [ ] Record the run URL in Session Notes

## Session Notes & Progress Ledger
_No sessions yet._
### 2026-12-18 (Session 1)
- **Verified (locally, same commands and flags as CI):**
  - `cargo fmt --all --check` ok. `scripts/check-dep-direction.sh` → "dependency direction ok (adr/0002)".
    Negative test: adding `ratatui` to clifexp-engine makes the script exit 1 and list crossterm/ratatui*. Reverted.
  - `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` clean. `cargo test --workspace --all-features --locked`: 4 passed.
  - `cargo deny check` (cargo-deny 0.22.3): advisories ok, bans ok, licenses ok, sources ok. Warnings: duplicate `windows-sys` (0.61/0.101)
    and `windows-link` (Windows targets only), plus `license-exception-not-encountered` for `libgit2-sys` (expected until git2 arrives in T027).
  - `rustup toolchain install --no-self-update` (rustup 1.29.0) installs/uses 1.100.1 from rust-toolchain.toml, so this is what CI runs.
  - The workflow YAML parses (jobs lint/test/deny). **actionlint was not run**: the Docker invocation was blocked by the permission classifier. `act` is not installed.
  - Action versions (latest major tags, `git ls-remote`, 2026-12-18): actions/checkout@v7, Swatinem/rust-cache@v2, EmbarkStudios/cargo-deny-action@v2.
- **KB Consulted:** none (no EvolusKB coverage). `cargo deny init` template for the 0.22 config schema.
- **Changes:** `.github/workflows/ci.yml`, `deny.toml`, `scripts/check-dep-direction.sh`, README CI badge.
- **Design:**
  - Jobs: `lint` (ubuntu: fmt + dependency direction), `test` (ubuntu/macos/windows: clippy + test, so cfg(windows)/cfg(macos) code is linted), `deny` (ubuntu, two matrix legs).
  - Triggers: push to every branch, PRs (skipped for same-repo PRs, already covered by push), manual dispatch. Concurrency cancels superseded runs.
  - `deny`: licenses/bans/sources block. The advisories leg uses `continue-on-error`, so a new RUSTSEC advisory is visible without blocking unrelated PRs.
  - deny.toml: graph over the 6 release targets with all features. `multiple-versions = "warn"` (Windows crates duplicate often). `syn@2` skipped (proc-macro only).
    Bans `openssl-sys` and `onig_sys` (adr/0011). `wildcards = "deny"`, unknown registries and git sources denied.
  - The dependency direction check is a script (runnable locally), not inline YAML. It checks the invariant itself (no ratatui/crossterm
    anywhere in the library crates' trees, for all targets and features) instead of matching `cargo tree -i` output, which changes when ratatui restructures.
- **Blocker:** the agent cannot push. `git ls-remote origin` with SSH BatchMode → `Permission denied (publickey)` (the key needs a passphrase or agent). `gh` is not installed.
  `main` has no commits on this machine, and nothing has been pushed yet.
- **Decision (user, 2026-12-18):** do not push anything; commit locally only. The first remote CI run is deferred until the user pushes.
  The remaining step "record the run URL" stays open. Whoever pushes first should check the run on all 3 OSes (the Windows/macOS clippy legs have never run).
- **Next:** the user reviews T003 for retirement. Then T004 test & bench harness.
- **Retired 2026-12-18:** approved by the user. Open after retirement: the first remote CI run (no push by user decision).
