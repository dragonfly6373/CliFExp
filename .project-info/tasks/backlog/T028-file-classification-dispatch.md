# [T028] File-type classification and open dispatch

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T028-file-classification-dispatch
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 2: Platform & Explorer)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/infer, docs.rs/syntect (SyntaxSet::find_syntax_for_file)
- **Local Specs & ADRs:** .project-info/specs/previews-and-renderers.md; —
- **Depends on:** T022
- **Status:** Backlog

## Objective
Implement `classify(path) -> OpenTarget` per previews-and-renderers.md §1 (extension first, then content sniff and text heuristic) and
the `open(entry)` dispatch: directory → cd, image → modal, document → tab, archive/data/binary → v1.0 fallback behavior. Include the size guards.

## Acceptance Criteria
- [ ] Table tests over the fixtures and synthetic files (no extension + shebang, UTF-16 BOM, NUL bytes, uppercase extensions)
- [ ] Archive/data files show the v1.0 fallback message or code view, as in the spec
- [ ] Sniffing reads at most 8 KB

## Implementation Steps
- [ ] Implement classify in `clifexp-render::classify`
- [ ] Implement dispatch in update() emitting the right Effect or overlay
- [ ] Tests

## Session Notes & Progress Ledger
_No sessions yet._
