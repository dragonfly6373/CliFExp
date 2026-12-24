# [T053] Code/text renderer with syntect and line numbers

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T053-renderer-code-text
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/syntect, docs.rs/two-face (optional extra syntaxes)
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md; project-info/adr/0009-document-render-pipeline-styleddoc.md, project-info/adr/0011-static-binary-dependency-policy.md
- **Depends on:** T051, T028
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement the code/text renderer: syntect (default-fancy) syntax detection by extension and first line, a line-number gutter, tab expansion, soft wrap with the `↪` gutter,
and windowed highlighting with state checkpoints every 1,000 lines so large files open instantly. Also upgrade the T026 preview pane to use highlighted heads.

## Acceptance Criteria
- [ ] Golden snapshots for main.rs, script.py, a JSON file and an unknown text file
- [ ] `.csv`, `.tsv` and `.json` open as highlighted text tabs and `/` search works in them (PO-approved A16; the table viewer replaces this in v1.5)
- [ ] Opening a 200k-line file shows the first screen in < 100 ms. Jumping to `G` highlights the target window within < 150 ms (bench)
- [ ] The size guard banner is shown for files > 20 MB (test with a sparse file)
- [ ] Theme choice: the 16-color mapping by default, truecolor themes when available

## Implementation Steps
- [ ] Load the SyntaxSet/ThemeSet once (lazy static) with the pre-dumped bundled sets
- [ ] Implement windowed highlighting plus checkpoints
- [ ] Map to StyledDoc
- [ ] Goldens and benches

## Session Notes & Progress Ledger
_No sessions yet._
