# [T055] HTML renderer

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/html2text (rich / RichAnnotation)
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md; project-info/adr/0009-document-render-pipeline-styleddoc.md
- **Depends on:** T054
- **Status:** Done (2026-12-24)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement HTML → StyledDoc using html2text's rich mode: map annotations to styles consistent with Markdown, strip script/style, collect links, build the outline from h1–h6
(this may need a light pre-pass with html5ever/scraper if html2text doesn't expose headings), and never fetch remote resources.

adr/0023: the heading/block pre-pass also records source lines, so T069 can switch between Formatted and Source without losing the position.

## Acceptance Criteria
- [x] Golden snapshots for page.html and a real-world saved page fixture (for example a docs page)
- [x] The outline is populated, so `:toc` works on HTML
- [x] A 5 MB HTML file renders in < 1 s on a worker (bench)

## Implementation Steps
- [x] Prototype html2text rich output and decide on the heading-extraction approach (notes)
- [x] Implement the mapping
- [x] Goldens and bench

## Session Notes & Progress Ledger
### 2026-12-24 (Claude Code, Opus 5.5, dev/init_app)
- **Verified:**
  - Gate passed: fmt, clippy `-D warnings`, 685 tests, dep direction, terminal restore, cargo deny.
  - Goldens: `page.html` at 70 and 40 columns, and a saved rustdoc page (`rustdoc-coderender.html`, generated from this repo) at 100.
  - Outline test: four headings, links collected, script and style text absent.
  - Smoke test: 10 malformed inputs and the 652 CommonMark examples, rendered as HTML at 5 widths, never panic and keep source lines monotonic.
  - Bench: 5 MB in 782 ms (release).
  - TUI: `page.html` renders formatted, and `t` lists its headings.
- **Changes:**
  - `clifexp_render::html`: an html5ever tokenizer sink that translates tokens into layout events.
  - `markdown::layout` is shared by both renderers.
  - `MAX_HIGHLIGHT_LINES` caps synchronous code-block highlighting per document.
  - The core worker dispatches HTML Formatted to the new renderer.
  - New `benches/html_render.rs`.
  - `html5ever` 0.40.1 added.
  - Spec updated: previews-and-renderers §3.
- **Deviations:**
  - The html5ever tokenizer replaces `html2text`, because `html2text` exposes neither headings nor source lines (the task allowed a pre-pass). There is no tree builder, so misnested markup follows token order, not the HTML5 adoption algorithm.
  - The highlight cap was added: highlighting about 6,000 code blocks made the 5 MB bench take 1.24 s.
- **Next:** T069 (view-mode toggle and pane peek).
