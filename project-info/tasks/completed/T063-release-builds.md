# [T063] Release builds for six targets and static-dependency verification

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 6: Hardening & Release)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: opensource.axo.dev/cargo-dist, doc.rust-lang.org/cargo/commands/cargo-publish.html, github.com/cross-rs/cross, github.com/rust-cross/cargo-zigbuild
- **Local Specs & ADRs:** project-info/specs/quality-and-nfr.md, project-info/specs/filesystem-platform.md; project-info/adr/0011-static-binary-dependency-policy.md, project-info/adr/0018-identity-license-distribution-paths.md, project-info/adr/0019-static-link-spike-results.md
- **Depends on:** T005, T003
- **Status:** Done (2026-12-25); the first CI runs wait for a push (carried to T065)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Set up the release pipeline decided by the PO (Q5, adr/0018). It covers:
- GitHub Releases as the primary channel, via GitHub Actions + cargo-dist (or a custom matrix if cargo-dist can't pass the static-link checks), with static archives and SHA256 checksums for the 6 targets on tag push;
- automatic crates.io publishing of all workspace crates in dependency order;
- the post-build verification of static linkage and binary size per quality-and-nfr.md §4.

## Acceptance Criteria
- [x] A dry-run release (`cargo dist plan`/build) produces all 6 artifacts in CI (`release.yml` workflow_dispatch; built and verified locally for both musl targets; the first CI run is carried to T065)
- [x] The verification step fails the build if a non-system dynamic dependency appears
- [x] Binary size < 15 MB (or a documented exception): TUI 10.4/9.4 MiB; desktop 23.8 MiB is a documented exception
- [x] `cargo publish --workspace --dry-run` succeeds in CI (passes locally; a job in `release.yml`). The real publish job runs only on a tag and needs a `CARGO_REGISTRY_TOKEN` secret configured by the user
- [x] No tag is pushed and no release published without explicit user approval
- [x] Toolchain per adr/0019 §2: `cargo zigbuild` for both musl targets, `+crt-static` for both MSVC targets in `.cargo/config.toml`, release job not failing on the `linker_messages` lint (xwin LNK4099). `spikes/linkcheck/check-static.sh` is promoted to `scripts/` and runs on all 6 artifacts, macOS included

## Implementation Steps
- [x] Ask the user to create the repo secrets (crates.io token) (asked in the 2026-12-25 hand-over)
- [x] Configure cargo-dist (or a hand-written workflow) and the targets
- [x] Add the verification scripts
- [x] Dry-run

## Session Notes & Progress Ledger
_No sessions yet._
### 2026-12-25 — Claude Code (Opus 5.5)
- **Verified (local, Linux x86_64):** `cargo zigbuild` (zig 0.15.2, cargo-zigbuild 0.25) for `x86_64-` and
  `aarch64-unknown-linux-musl`: `scripts/check-static.sh --max-mb 15` → static ELF, 10.4 MiB and 9.4 MiB. Desktop
  `x86_64-unknown-linux-gnu`: `--gui` → glibc only (libgcc_s, libm, libc), 23.8 MiB. Negative controls: the glibc binary without
  `--gui` → FAIL (dynamically linked); `--max-mb 15` on the desktop → FAIL. `scripts/package-release.py` made a `.tar.gz` and a `.zip`
  whose `.sha256` files pass `sha256sum -c`. `cargo publish --workspace --dry-run --locked` packaged and verified all 6 crates in
  dependency order. Full gate green (817 tests).
- **Changes:** `.github/workflows/release.yml`; `.cargo/config.toml` (`+crt-static` for both MSVC targets);
  `scripts/check-static.sh` (promoted, `--gui`, `--max-mb`, more Windows OS DLLs for the desktop: dwmapi, imm32, opengl32,
  propsys, version); `scripts/package-release.py`; `.gitignore` `/dist/`; `spikes/linkcheck` removed as its README asked.
  Spec: quality-and-nfr.md §4.
- **Deviations:** a hand-written matrix instead of cargo-dist; Windows and Apple targets build on native runners, so the xwin
  `LNK4099` note does not apply (and no Microsoft CRT licence was accepted locally); the release is created as a **draft**; the
  desktop ships as glibc builds for Linux (adr/0020) next to the static TUI; the desktop has no size limit (documented exception).
  The Windows allowlist for the desktop's imports is untested until the first Windows run. The workspace version is still 0.1.0:
  tagging v1.0.0 needs a version bump first (T065).
- **Needs the user:** create the `CARGO_REGISTRY_TOKEN` secret and, if wanted, required reviewers on the `release` environment;
  run the Release workflow by hand once (dry run) after the next push.
- **Next:** T064 user docs and license.

### 2026-12-25 follow-up (T065, PO decision)
- v1.0.0 is released for Linux only. The four macOS and Windows entries were removed from the `build` matrix of
  `release.yml`; T127 adds them back with the macOS and Windows checks. ci.yml still builds and tests on all three OSes.
