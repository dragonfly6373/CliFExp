# [T002] Cargo workspace skeleton with four crates, lints and release profile

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T002-workspace-skeleton
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 0: Bootstrap)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: doc.rust-lang.org/cargo/reference/workspaces.html
- **Local Specs & ADRs:** .project-info/specs/architecture.md, .project-info/specs/quality-and-nfr.md; .project-info/adr/0002-cargo-workspace-crate-boundaries.md, .project-info/adr/0011-static-binary-dependency-policy.md, .project-info/adr/0018-identity-license-distribution-paths.md
- **Depends on:** T001
- **Status:** Completed (approved by the user 2026-12-18)

## Objective
Create the workspace layout from specs/architecture.md §1: `clifexp-platform`, `clifexp-engine`, `clifexp-render` and the `clifexp` binary.
Include shared lints, a shared dependency table and the release profile. The binary prints its version and exits.
Add the license files and crates.io-ready package metadata (`MIT OR Apache-2.0`, adr/0018).

## Acceptance Criteria
- [x] `cargo build --workspace` and `cargo test --workspace` pass with zero warnings
- [x] `[workspace.dependencies]` declares versions once; crates use `workspace = true`
- [x] `[workspace.lints]` sets `unsafe_code = "deny"` (overridden only in the platform crate's `windows` module) and selected clippy lints
- [x] `[profile.release]` matches quality-and-nfr.md §4
- [x] `clifexp --version` prints the name and version (from `clap` derive on the binary's argv)
- [x] `LICENSE-MIT` and `LICENSE-APACHE` are at the root. Every crate has `license = "MIT OR Apache-2.0"`, `repository`, `description` and `readme`, and `cargo package --workspace --list` succeeds
- [x] The dependency direction in adr/0002 holds (verified with `cargo tree -e normal -i ratatui`, which shows only the bin crate)

## Implementation Steps
- [x] Create the root `Cargo.toml` with `[workspace] members = ["crates/*"]`, resolver = "3" (or "2" if the edition requires it)
- [x] Scaffold the 4 crates with `lib.rs` / `main.rs` and a module stub per spec section
- [x] Add `clap` (derive) to the binary for `--version`, `--help`, `[PATH]` start dir
- [x] Add `rustfmt.toml` (max_width 110, imports_granularity=Crate) and `clippy.toml`
- [x] Commit

## Session Notes & Progress Ledger
### 2026-12-18 (Session 1)
- **Verified** (toolchain 1.100.1, from `cargo clean`):
  - `cargo build --workspace`: 0 warnings. `cargo test --workspace`: 4 passed (bin `cli::tests`), 0 failed.
  - `cargo clippy --workspace --all-targets -- -D warnings`: clean. `cargo fmt --all --check`: clean.
  - `clifexp --version` → `clifexp 0.1.0`; `--help` shows `Usage: clifexp [PATH]`; running it without flags prints the start dir and exits 0.
  - `cargo tree -e normal -i ratatui` → only `clifexp` (bin). `crossterm` → `clifexp` and `ratatui-crossterm` (one version, 0.29.0).
    `cargo tree -e normal -p clifexp-engine` / `-p clifexp-render` → only `clifexp-platform`.
  - `cargo package --workspace --list` succeeds. Each crate ships `LICENSE-MIT`, `LICENSE-APACHE` and `README.md`.
    A full `cargo package --workspace --allow-dirty` also verify-builds all 4 crates (from cargo's temporary local registry).
  - `cargo build --release`: 607 KiB stripped binary (lto=fat, codegen-units=1).
- **KB Consulted:** none (no EvolusKB coverage). `cargo info` for current versions: clap 4.6.10, ratatui 0.30.2, crossterm 0.29.0.
- **Changes:** root `Cargo.toml` (workspace, `[workspace.package]`, `[workspace.dependencies]`, `[workspace.lints]`, `[profile.release]`),
  `Cargo.lock` (committed, since it is a binary workspace), `rustfmt.toml`, `clippy.toml`, `LICENSE-MIT`, `LICENSE-APACHE`, `crates/*` (4 crates:
  manifests, crate READMEs with the "internal crate, no semver guarantees" note from adr/0018, module stubs whose doc comments name the spec section and the implementing task).
- **Decisions and deviations:**
  - Edition 2024, resolver "3", `rust-version = "1.100"` (equal to the pinned toolchain: only this version is tested).
  - **Cargo 1.100 warns on unused dependencies by default** (`cargo::unused_dependencies`). The ADR 0002 edges (engine/render → platform,
    bin → all, plus `ratatui`/`crossterm`) are kept as `use <crate> as _;` lines, each with a comment to remove it at first real use. The lint stays on.
  - `ratatui` and `crossterm` were added to the bin now (not in T010), so that the `cargo tree -i ratatui` acceptance check has something to inspect.
  - `unsafe_code = "deny"` (not `forbid`) so that `clifexp-platform/src/windows.rs` (`#[cfg(windows)] #[allow(unsafe_code)] mod windows;`) can override it.
  - Clippy: no whole `pedantic` group. 19 selected lints (casts, idioms, `dbg_macro`, `todo`), see the root `Cargo.toml`.
  - `imports_granularity = "Crate"` was dropped from `rustfmt.toml`: it is nightly-only, and stable rustfmt prints a warning on every run.
  - License files: `LICENSE-APACHE` is the standard rust-lang form of the Apache 2.0 text (terms only, copied from the anyhow 1.0.105 crate, the same text that 181 crates in the local registry use).
    `LICENSE-MIT` says "Copyright (c) 2026 The clifexp contributors". **The user should confirm the copyright holder.**
    Each crate has relative symlinks `LICENSE-{MIT,APACHE} -> ../../LICENSE-*`, because cargo does not package root files for member crates.
    On Windows checkouts with `core.symlinks=false` these become text stubs, so publishing must run on Linux (T063).
- **Notes for later tasks:**
  - T003: add the dependency direction check to CI (`cargo tree -e normal -i ratatui` / `-i crossterm` must list only `clifexp` and `ratatui-crossterm`).
    `cargo tree -d` shows `syn` 2.0.119 and 3.0.10 (proc-macros only, build time). Allow them in `cargo-deny`'s `multiple-versions` config.
  - T010: remove the `use crossterm as _; use ratatui as _;` placeholders in `main.rs` once they are used.
- **Next:** the user reviews T002 (including the MIT copyright line). Then T003 CI pipeline.
- **Retired 2026-12-18:** approved by the user. The MIT copyright line was not changed ("The clifexp contributors"); this is still open for the user to confirm before the first publish (T063).
