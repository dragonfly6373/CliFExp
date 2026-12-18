# [T001] Install Rust toolchain and initialize git repository

## Metadata
- **Owner:** nguyen.dang@evolus.vn (commits as nguyendang5389@gmail.com per repo config) and Claude Code (Opus 5.5)
- **Branch:** task/T001-toolchain-and-repo
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 0: Bootstrap)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: rustup.rs, rust-lang.github.io/rustup/overrides.html
- **Local Specs & ADRs:** .project-info/specs/product-scope.md, .project-info/specs/quality-and-nfr.md; .project-info/adr/0001-rust-ratatui-crossterm-stack.md, .project-info/adr/0018-identity-license-distribution-paths.md
- **Depends on:** none
- **Status:** Active

## Objective
Install the Rust toolchain on the dev machine (currently missing: `cargo`/`rustc` are not on PATH), and turn the
project directory (currently not a git repository) into a git repository on a `main` branch with a sensible `.gitignore`.
The name is decided: `clifexp` (Q1, adr/0018). Check that the crate names are free on crates.io before T002 reserves them in manifests.

## Acceptance Criteria
- [x] `rustup show` prints a stable toolchain, and `cargo --version` works in a new shell
- [x] `rust-toolchain.toml` pins `channel` (stable version number), `components = [rustfmt, clippy]` and the ~~6 release~~ 2 Linux musl `targets` (deviation, see notes)
- [x] `git status` works at the project root. `.gitignore` covers `/target`, `*.swp`, `.DS_Store` and keeps the existing `.project-info/` ignore rule (continuity state stays local)
- [x] `clifexp`, `clifexp-platform`, `clifexp-engine`, `clifexp-render` and `clifexp-remote` are confirmed free on crates.io (or the conflict is reported to the user before T002)
- [x] The first commit contains ~~only~~ the toolchain file, .gitignore and a README stub, plus the `.project-info/` continuity set staged by the user (deviation, see notes)

## Implementation Steps
- [x] Install rustup (user-local), stable toolchain, rustfmt, clippy (done by the user)
- [x] Add targets: x86_64/aarch64 unknown-linux-musl; install `cargo-deny`, `cargo-insta`, `cargo-llvm-cov` (`cargo-zigbuild` deferred to T005)
- [x] `git init -b main`; merge the existing root `.gitignore` with the Rust ignores (the repo already existed, created by the user)
- [x] Write `rust-toolchain.toml`
- [x] Check crate-name availability on crates.io (ask the user before any external lookup)
- [x] Commit; record versions installed in Session Notes

## Session Notes & Progress Ledger
### 2026-12-18 (Session 1)
- **Verified:**
  - `bash -lc 'cargo --version'` → cargo 1.100.1 (3acc79c0c 2026-11-05); rustc 1.100.1 (20ddd0171 2026-11-25).
  - `rustup show active-toolchain` → `1.100.1-x86_64-unknown-linux-gnu (overridden by rust-toolchain.toml)`.
  - Installed targets: `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl`. Components: rustfmt, clippy, llvm-tools.
  - `git check-ignore` confirms `.project-info/` and `/target/` are ignored.
- **KB Consulted:** none (no EvolusKB coverage). rustup docs on toolchain files.
- **Changes:** `rust-toolchain.toml` (new), `.gitignore` (merged: continuity, Rust, insta, coverage, editor/OS, env), `README.md` (stub with the dual-license section; the LICENSE files land in T002).
- **Environment discoveries:**
  - Rust was installed by the user. `~/.cargo/bin` is added by `.profile`/`.bashrc` (new shells only). This agent session exports it manually.
  - **The git repo already existed** (`main`, no commits), with remote `origin = git@github.com:dragonfly6373/CliFExp.git` and a local identity `Nguyen Dang <nguyendang5389@gmail.com>`. It was left as-is.
  - `git ls-remote origin` timed out after 20 s (SSH likely waiting for a passphrase or host-key prompt), so the remote's state is unknown.
  - The repo is named `CliFExp` on GitHub. GitHub URLs are case-insensitive, so `repository = "https://github.com/dragonfly6373/clifexp"` resolves (ADR 0018 slug `clifexp`).
- **Deviations:**
  - The toolchain file lists only the 2 Linux musl targets, not all 6. The macOS/Windows targets are added per CI runner in T063, which avoids downloading unusable std libraries locally and in CI.
  - `profile = "minimal"` plus `llvm-tools-preview` (needed by cargo-llvm-cov).
- **Tools installed** (`cargo install --locked`): cargo-deny 0.22.3, cargo-insta 1.49.0, cargo-llvm-cov 0.9.4.
- **crates.io check** (approved by the user): `GET https://crates.io/api/v1/crates/<name>` → HTTP 404 (free) for `clifexp`, `clifexp-platform`, `clifexp-engine`, `clifexp-render` and `clifexp-remote` (2026-12-18). The names are not reserved, so T002/T063 should publish early if squatting is a concern.
- **First commit:** on branch `dev/init_app` (created by the user; `main` has no commits). The user force-staged `.project-info/` (the root `.gitignore` still lists it). The agent unstaged `.project-info/local.env`, per `.project-info/.gitignore` (machine paths/credentials).
- **Open:** the remote's state is unknown (ls-remote timeout). Does `.project-info/` stay in the root `.gitignore` now that it is tracked? Raised with the user.
- **Next:** the user reviews T001 for retirement (move to `tasks/completed/`), then T002 workspace skeleton.
