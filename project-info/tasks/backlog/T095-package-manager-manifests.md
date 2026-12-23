# [T095] Package manager manifests: Homebrew tap, Scoop, Winget

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T095-package-manager-manifests
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 10: Developer & Cross-Platform Utilities)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: opensource.axo.dev/cargo-dist (homebrew installer), github.com/ScoopInstaller/Scoop/wiki/App-Manifests, github.com/microsoft/winget-pkgs
- **Local Specs & ADRs:** project-info/specs/quality-and-nfr.md; project-info/adr/0018-identity-license-distribution-paths.md
- **Depends on:** T063
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Post-v1.0 distribution (Q5): generate and publish a Homebrew tap formula (`brew install <tap>/clifexp`), a Scoop bucket manifest (`scoop install clifexp`) and Winget manifests from the
GitHub Release artifacts and checksums, automated in the release workflow where the channel allows it (Winget goes through a PR to microsoft/winget-pkgs).

## Acceptance Criteria
- [ ] A test install on macOS (brew), Windows (scoop, winget) and Linux (brew) from the latest release works and `clifexp --version` matches
- [ ] Manifests update automatically on a tagged release (Winget via an automated PR)
- [ ] Creating the tap/bucket repos and the first Winget PR are done only with explicit user approval

## Implementation Steps
- [ ] Ask the user for the tap/bucket repo names
- [ ] Configure the cargo-dist Homebrew installer, plus Scoop/Winget generation
- [ ] Test installs

## Session Notes & Progress Ledger
_No sessions yet._
