# [T084] CSV/TSV table viewer

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T084-table-viewer-csv
- **Parent Plan:** [project-info/plans/v1.5-power-cli.md] (Phase 9: Media & Data Tools)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/csv
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md; project-info/adr/0009-document-render-pipeline-styleddoc.md
- **Depends on:** T065
- **Status:** Backlog (provisional: re-assess scope before activation)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Add a `TableDoc` tab kind with a virtualized grid (row and column virtualization, sticky header, column widths from a sample p95 capped at 40) for CSV/TSV with delimiter sniffing,
`:header off`, `h/l`/`H/L` column navigation and status `row r/n · col c/m` (FR-4.3).

## Acceptance Criteria
- [ ] Snapshots at 100×30 and 160×40 for the fixtures (quoted fields, unicode, ragged rows)
- [ ] A 1-million-row CSV opens progressively and scrolls with p99 input latency < 16 ms (via the T061 HUD)

## Implementation Steps
- [ ] TableDoc model in clifexp-render
- [ ] Grid widget
- [ ] Tests and bench

## Session Notes & Progress Ledger
_No sessions yet._
