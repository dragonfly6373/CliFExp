# [T005] Static-linking spike for risky dependencies on musl and Windows

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T005-static-linking-spike
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 0: Bootstrap)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/git2, docs.rs/syntect, docs.rs/trash, docs.rs/arboard, docs.rs/ratatui-image, docs.rs/pdf-extract
- **Local Specs & ADRs:** .project-info/specs/quality-and-nfr.md, .project-info/specs/filesystem-platform.md; .project-info/adr/0011-static-binary-dependency-policy.md
- **Depends on:** T002
- **Status:** Backlog

## Objective
De-risk NFR-4 early. Build a throwaway binary (`spikes/linkcheck`, not part of the workspace default members) that links
git2 (vendored, no default features), syntect (default-fancy), trash, arboard, image, ratatui-image and pdf-extract. Build it for
`x86_64-unknown-linux-musl`, plus Windows MSVC `+crt-static` when available, and verify that no dynamic library outside the OS is required.

## Acceptance Criteria
- [ ] musl build succeeds; `ldd` reports "not a dynamic executable" (or `file` shows statically linked)
- [ ] No `dbus`/`libX11`/`libssl` runtime link is present (`trash` and `arboard` verified as pure Rust on Linux)
- [ ] Windows `+crt-static` build verified via CI or a Windows machine; `dumpbin /dependents` lists only system DLLs
- [ ] Binary size of the spike is recorded
- [ ] If any crate fails the policy, a superseding ADR is written with the replacement (for example `gix` instead of `git2`)

## Implementation Steps
- [ ] Create spikes/linkcheck that calls one API from each crate
- [ ] Build musl via `cargo zigbuild` or `cross`; inspect it
- [ ] Run a Windows build in CI (temporary job) or ask the user for a Windows box
- [ ] Write the findings in Session Notes; update adr/0011 via a new ADR if needed

## Session Notes & Progress Ledger
_No sessions yet._
