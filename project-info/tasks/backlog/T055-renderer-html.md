# [T055] HTML renderer

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T055-renderer-html
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/html2text (rich / RichAnnotation)
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md; project-info/adr/0009-document-render-pipeline-styleddoc.md
- **Depends on:** T054
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement HTML → StyledDoc using html2text's rich mode: map annotations to styles consistent with Markdown, strip script/style, collect links, build the outline from h1–h6
(this may need a light pre-pass with html5ever/scraper if html2text doesn't expose headings), and never fetch remote resources.

adr/0023: the heading/block pre-pass also records source lines, so T069 can switch between Formatted and Source without losing the position.

## Acceptance Criteria
- [ ] Golden snapshots for page.html and a real-world saved page fixture (for example a docs page)
- [ ] The outline is populated, so `:toc` works on HTML
- [ ] A 5 MB HTML file renders in < 1 s on a worker (bench)

## Implementation Steps
- [ ] Prototype html2text rich output and decide on the heading-extraction approach (notes)
- [ ] Implement the mapping
- [ ] Goldens and bench

## Session Notes & Progress Ledger
_No sessions yet._
