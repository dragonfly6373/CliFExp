# [T087] Parquet table viewer

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T087-table-viewer-parquet
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 9: Media & Data Tools)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/parquet, docs.rs/arrow
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md, project-info/specs/product-scope.md; project-info/adr/0011-static-binary-dependency-policy.md
- **Depends on:** T084, T086
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Open `.parquet` files in the TableDoc viewer (BRD v2.1 FR-4.3): read the schema and lazily read row groups through the `parquet` crate with statically linkable codecs only,
map the Arrow types to cell display and sort keys, and gate it behind the `parquet` cargo feature. Measure the binary-size cost and decide default-on vs off (record in notes; ADR if off).

## Acceptance Criteria
- [ ] Fixtures (snappy, zstd, gzip; nested/list columns shown as JSON text) render in snapshots
- [ ] A 1 GB Parquet file opens showing the first page in < 1 s, and scrolling only reads the needed row groups
- [ ] `:sort` and `/` filter work using the schema types (T086 reuse)
- [ ] The binary-size delta is recorded. adr/0011 static-link verification passes (no new dynamic deps)

## Implementation Steps
- [ ] Spike the dependency size and static-link check
- [ ] Implement the TableDoc source for Parquet
- [ ] Tests and measurements

## Session Notes & Progress Ledger
_No sessions yet._
