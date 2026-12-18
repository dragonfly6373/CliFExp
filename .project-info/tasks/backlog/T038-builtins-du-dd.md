# [T038] Disk builtins: du, dd

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T038-builtins-du-dd
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 3: Command Engine)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/rayon
- **Local Specs & ADRs:** .project-info/specs/command-language.md, .project-info/specs/product-scope.md; —
- **Depends on:** T033
- **Status:** Backlog

## Objective
Implement `du` (-s -h -a -d N; apparent size; hard links counted once on Unix) and the `dd` subset (`if= of= bs= count= skip= seek= status=`) for
regular files only (product-scope A11), with cancellation.

## Acceptance Criteria
- [ ] du tests: nested tree sizes, `-d 1`, `-s`, a hard-linked file counted once (Unix CI)
- [ ] dd tests: full copy, `skip`/`seek`/`count` byte-exact against expected slices, `bs=1M` suffix parsing, refusal for device paths
- [ ] Both respect Ctrl+C cancellation

## Implementation Steps
- [ ] Implement du with a rayon-parallel walk
- [ ] Implement dd with a hand-parsed `key=value` arg style (not clap)
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
