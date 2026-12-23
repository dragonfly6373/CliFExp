# [T093] Clipboard yank with OSC 52 fallback

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T093-clipboard-yank
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 10: Developer & Cross-Platform Utilities)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/arboard
- **Local Specs & ADRs:** project-info/specs/configuration.md, project-info/specs/filesystem-platform.md; project-info/adr/0011-static-binary-dependency-policy.md, project-info/adr/0019-static-link-spike-results.md
- **Depends on:** T070, T065
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement `:yank path|name|content` per configuration.md §4: arboard for text and images, with an OSC 52 text fallback (tmux passthrough) when no display is available and size limits (FR-5.3).

## Acceptance Criteria
- [ ] Manual verification on Linux X11, Wayland, macOS, Windows and over SSH (OSC 52), recorded in notes
- [ ] Unit tests for the OSC 52 encoding and tmux wrapping, and the size-limit refusal
- [ ] `arboard = 3.7` with `default-features = false, features = ["image-data", "wayland-data-control"]` per adr/0019 §1. BSL-1.0 (clipboard-win, error-code) is already allowed in `deny.toml`

## Implementation Steps
- [ ] Clipboard backend trait with arboard and OSC 52 implementations
- [ ] Commands
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
