# [T082] Archive peek modal (zip, tar.gz, 7z)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T082-archive-peek-modal
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 9: Media & Data Tools)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/zip, docs.rs/tar, docs.rs/sevenz-rust2
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md; project-info/adr/0011-static-binary-dependency-policy.md
- **Depends on:** T065
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Opening an archive shows a floating collapsible tree modal (name, size, compressed size, mtime) built by streaming readers on a worker (capped at 100k entries with a banner).
Supports zip, tar, tar.gz/tgz and 7z (FR-3.5). Verify that `sevenz-rust2` meets adr/0011.

## Acceptance Criteria
- [ ] Snapshots for each archive type fixture
- [ ] A 50k-entry tar.gz lists without blocking the UI. Truncation banner test
- [ ] Encrypted/corrupt archives give an error body

## Implementation Steps
- [ ] Archive listing module with a unified entry model
- [ ] Tree modal widget (expand/collapse with `l`/`h`/Enter)
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
