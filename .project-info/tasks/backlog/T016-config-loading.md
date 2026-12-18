# [T016] Config loading with defaults and OS-native paths

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T016-config-loading
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/directories, docs.rs/toml, docs.rs/serde
- **Local Specs & ADRs:** .project-info/specs/configuration.md, .project-info/specs/filesystem-platform.md; .project-info/adr/0012-configuration-and-persistence.md, .project-info/adr/0018-identity-license-distribution-paths.md, .project-info/adr/0017-local-delete-semantics-trash-fallback.md
- **Depends on:** T002
- **Status:** Backlog

## Objective
Implement `Config` (serde, all fields defaulted) per configuration.md §1. Load it from the PO-specified location (`BaseDirs::config_dir()/clifexp/config.toml`, adr/0018) or `$CLIFEXP_CONFIG`.
Collect unknown-key warnings. On a malformed file, report the error and continue with defaults. Add `--config <path>` and `--print-default-config` CLI flags.

## Acceptance Criteria
- [ ] Missing file → defaults. Malformed file → defaults plus an error message surfaced in the status line on the first frame
- [ ] Unknown keys produce warnings available to `:messages` (via `serde_ignored`)
- [ ] `clifexp --print-default-config` outputs a commented TOML that round-trips into `Config::default()`
- [ ] Precedence test: `--config <path>` > `$CLIFEXP_CONFIG` > default path (PO-approved A18)
- [ ] Unit tests for each case using tempdirs
- [ ] Path tests per OS (CI matrix): Linux `$XDG_CONFIG_HOME/clifexp/config.toml` (default `~/.config/clifexp/config.toml`), macOS `~/Library/Application Support/clifexp/config.toml`, Windows `%APPDATA%\clifexp\config.toml` (no extra `config\` level)
- [ ] `general.trash_fallback` (prompt|permanent|error, default prompt) is parsed and validated

## Implementation Steps
- [ ] Define the `Config` structs in `clifexp-platform::config`
- [ ] Implement the loader with `serde_ignored`
- [ ] Add the CLI flags in the binary
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
