# [T016] Config loading with defaults and OS-native paths

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/phase1-foundation
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/directories, docs.rs/toml, docs.rs/serde
- **Local Specs & ADRs:** .project-info/specs/configuration.md, .project-info/specs/filesystem-platform.md; .project-info/adr/0012-configuration-and-persistence.md, .project-info/adr/0018-identity-license-distribution-paths.md, .project-info/adr/0017-local-delete-semantics-trash-fallback.md
- **Depends on:** T002
- **Status:** Completed

## Objective
Implement `Config` (serde, all fields defaulted) per configuration.md §1. Load it from the PO-specified location (`BaseDirs::config_dir()/clifexp/config.toml`, adr/0018) or `$CLIFEXP_CONFIG`.
Collect unknown-key warnings. On a malformed file, report the error and continue with defaults. Add `--config <path>` and `--print-default-config` CLI flags.

## Acceptance Criteria
- [x] Missing file → defaults. Malformed file → defaults plus an error message surfaced in the status line on the first frame
- [x] Unknown keys produce warnings available to `:messages` (via `serde_ignored`)
- [x] `clifexp --print-default-config` outputs a commented TOML that round-trips into `Config::default()`
- [x] Precedence test: `--config <path>` > `$CLIFEXP_CONFIG` > default path (PO-approved A18)
- [x] Unit tests for each case using tempdirs
- [x] Path tests per OS (CI matrix): Linux `$XDG_CONFIG_HOME/clifexp/config.toml` (default `~/.config/clifexp/config.toml`), macOS `~/Library/Application Support/clifexp/config.toml`, Windows `%APPDATA%\clifexp\config.toml` (no extra `config\` level)
- [x] `general.trash_fallback` (prompt|permanent|error, default prompt) is parsed and validated

## Implementation Steps
- [x] Define the `Config` structs in `clifexp-platform::config`
- [x] Implement the loader with `serde_ignored`
- [x] Add the CLI flags in the binary
- [x] Tests

## Session Notes & Progress Ledger
### 2026-12-21 (Session 1)
- **Verified:**
  - `cargo test --workspace`: all 95 tests passed (60 `clifexp` unit tests, 3 `clifexp` CLI integration tests including `help_output` snapshot and `print_default_config_round_trips`, 32 `clifexp-platform` unit tests).
  - `cargo clippy --workspace --all-targets -- -D warnings`: passed with 0 warnings.
  - `rustfmt --edition 2024` on all modified files: clean.
- **KB Consulted:** Local specs (`configuration.md`, `filesystem-platform.md`) and ADRs (`0012`, `0017`, `0018`).
- **Changes:**
  - Added `directories 6.0.0`, `serde 1.0.230` (`derive`), `serde_ignored 0.1.14`, `toml 0.8.23` to `Cargo.toml` and `crates/clifexp-platform/Cargo.toml`.
  - Implemented OS-native path resolution and precedence in `crates/clifexp-platform/src/dirs.rs`.
  - Implemented `Config` structs, `DEFAULT_CONFIG_TOML`, `serde_ignored` loader, and tempdir unit tests in `crates/clifexp-platform/src/config.rs`.
  - Added `--config <PATH>` and `--print-default-config` in `crates/clifexp/src/cli.rs`, updated `crates/clifexp/tests/snapshots/cli__help_output.snap` and added `print_default_config_round_trips` in `crates/clifexp/tests/cli.rs`.
  - Wired startup config loading into `crates/clifexp/src/main.rs` and added `apply_loaded_config` / `messages` in `crates/clifexp/src/state/types.rs`.
- **Next:** Awaiting user review to commit on `dev/phase1-foundation`, move T016 to `.project-info/tasks/completed/`, mark T016 done in `v1.0-mvp.md`, and activate T017.
