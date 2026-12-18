# [T002] Cargo workspace skeleton with four crates, lints and release profile

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T002-workspace-skeleton
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 0: Bootstrap)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: doc.rust-lang.org/cargo/reference/workspaces.html
- **Local Specs & ADRs:** .project-info/specs/architecture.md, .project-info/specs/quality-and-nfr.md; .project-info/adr/0002-cargo-workspace-crate-boundaries.md, .project-info/adr/0011-static-binary-dependency-policy.md, .project-info/adr/0018-identity-license-distribution-paths.md
- **Depends on:** T001
- **Status:** Backlog

## Objective
Create the workspace layout from specs/architecture.md §1: `clifexp-platform`, `clifexp-engine`, `clifexp-render` and the `clifexp` binary.
Include shared lints, a shared dependency table and the release profile. The binary prints its version and exits.
Add the license files and crates.io-ready package metadata (`MIT OR Apache-2.0`, adr/0018).

## Acceptance Criteria
- [ ] `cargo build --workspace` and `cargo test --workspace` pass with zero warnings
- [ ] `[workspace.dependencies]` declares versions once; crates use `workspace = true`
- [ ] `[workspace.lints]` sets `unsafe_code = "deny"` (overridden only in the platform crate's `windows` module) and selected clippy lints
- [ ] `[profile.release]` matches quality-and-nfr.md §4
- [ ] `clifexp --version` prints the name and version (from `clap` derive on the binary's argv)
- [ ] `LICENSE-MIT` and `LICENSE-APACHE` are at the root. Every crate has `license = "MIT OR Apache-2.0"`, `repository`, `description` and `readme`, and `cargo package --workspace --list` succeeds
- [ ] The dependency direction in adr/0002 holds (verified with `cargo tree -e normal -i ratatui`, which shows only the bin crate)

## Implementation Steps
- [ ] Create the root `Cargo.toml` with `[workspace] members = ["crates/*"]`, resolver = "3" (or "2" if the edition requires it)
- [ ] Scaffold the 4 crates with `lib.rs` / `main.rs` and a module stub per spec section
- [ ] Add `clap` (derive) to the binary for `--version`, `--help`, `[PATH]` start dir
- [ ] Add `rustfmt.toml` (max_width 110, imports_granularity=Crate) and `clippy.toml`
- [ ] Commit

## Session Notes & Progress Ledger
_No sessions yet._
