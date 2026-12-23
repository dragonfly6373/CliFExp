# [T063] Release builds for six targets and static-dependency verification

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T063-release-builds
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 6: Hardening & Release)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: opensource.axo.dev/cargo-dist, doc.rust-lang.org/cargo/commands/cargo-publish.html, github.com/cross-rs/cross, github.com/rust-cross/cargo-zigbuild
- **Local Specs & ADRs:** project-info/specs/quality-and-nfr.md, project-info/specs/filesystem-platform.md; project-info/adr/0011-static-binary-dependency-policy.md, project-info/adr/0018-identity-license-distribution-paths.md, project-info/adr/0019-static-link-spike-results.md
- **Depends on:** T005, T003
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Set up the release pipeline decided by the PO (Q5, adr/0018). It covers:
- GitHub Releases as the primary channel, via GitHub Actions + cargo-dist (or a custom matrix if cargo-dist can't pass the static-link checks), with static archives and SHA256 checksums for the 6 targets on tag push;
- automatic crates.io publishing of all workspace crates in dependency order;
- the post-build verification of static linkage and binary size per quality-and-nfr.md §4.

## Acceptance Criteria
- [ ] A dry-run release (`cargo dist plan`/build) produces all 6 artifacts in CI
- [ ] The verification step fails the build if a non-system dynamic dependency appears
- [ ] Binary size < 15 MB (or a documented exception)
- [ ] `cargo publish --workspace --dry-run` succeeds in CI. The real publish job runs only on a tag and needs a `CARGO_REGISTRY_TOKEN` secret configured by the user
- [ ] No tag is pushed and no release published without explicit user approval
- [ ] Toolchain per adr/0019 §2: `cargo zigbuild` for both musl targets, `+crt-static` for both MSVC targets in `.cargo/config.toml`, release job not failing on the `linker_messages` lint (xwin LNK4099). `spikes/linkcheck/check-static.sh` is promoted to `scripts/` and runs on all 6 artifacts, macOS included

## Implementation Steps
- [ ] Ask the user to create the repo secrets (crates.io token)
- [ ] Configure cargo-dist (or a hand-written workflow) and the targets
- [ ] Add the verification scripts
- [ ] Dry-run

## Session Notes & Progress Ledger
_No sessions yet._
