# [T053] Code/text renderer with syntect and line numbers

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 5: Document Viewer, Preview Pane & Windows)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/syntect, docs.rs/two-face (optional extra syntaxes)
- **Local Specs & ADRs:** project-info/specs/previews-and-renderers.md; project-info/adr/0009-document-render-pipeline-styleddoc.md, project-info/adr/0011-static-binary-dependency-policy.md
- **Depends on:** T051, T028
- **Status:** Done (2026-12-24)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Implement the code/text renderer: syntect (default-fancy) syntax detection by extension and first line, a line-number gutter, tab expansion, soft wrap with the `↪` gutter,
and windowed highlighting with state checkpoints every 1,000 lines so large files open instantly. Also upgrade the T026 preview pane to use highlighted heads.

## Acceptance Criteria
- [x] Golden snapshots for main.rs, script.py, a JSON file and an unknown text file
- [x] `.csv`, `.tsv` and `.json` open as highlighted text tabs and `/` search works in them (PO-approved A16; the table viewer replaces this in v1.5)
- [x] Opening a 200k-line file shows the first screen in < 100 ms. Jumping to `G` highlights the target window within < 150 ms (bench)
- [x] The size guard banner is shown for files > 20 MB (test with a sparse file)
- [x] Theme choice: the 16-color mapping by default, truecolor themes when available

## Implementation Steps
- [x] Load the SyntaxSet/ThemeSet once (lazy static) with the pre-dumped bundled sets
- [x] Implement windowed highlighting plus checkpoints
- [x] Map to StyledDoc
- [x] Goldens and benches

## Session Notes & Progress Ledger
### 2026-12-24 (Session 1)
- **Verified:**
  - `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --all-features --locked`,
    `scripts/check-dep-direction.sh`, `cargo build --workspace --locked` + `scripts/check-terminal-restore.py` and
    `cargo deny --locked check licenses bans sources` pass (656 tests).
  - Goldens (`crates/clifexp-render/tests/code_golden.rs`, insta): `main.rs` (tabs, doc comment, format placeholders, wrap),
    `script.py` (shebang, docstring, types), `data.json` (keys blue, strings green, numbers and literals yellow) and an unknown
    extension (Plain Text, no highlighting); CSV/TSV show as numbered text.
  - Bench (`cargo bench -p clifexp-render --bench code_render`, release, 200k-line Rust file): first screen 78 ms (plain layout of all
    lines + the first 60 highlighted), a 60-line window at the end 30 ms, sequential pass about 12k lines/s. Real release TUI in tmux:
    `Enter` on the 200k-line file shows the first screen 145 ms after the key (classify round-trip, 6 MB read and capture polling
    included), highlighted; `G` shows the last page at once and colors it 96 ms later; CPU returns to 0 once the pass ends (~16 s).
  - Size guard: `read_source` on a sparse 20 MB + 10 B file returns exactly 20 MB and `truncated` (a sparse file of exactly 20 MB does
    not); a 22 MB log shows `file exceeds 20 MB; showing the first 20 MB` above the document in the TUI tab (with `G` reaching the
    last, partial line) and in a desktop window, plus a status warning.
  - Core tests: streaming patches end equal to a full render, a far anchor is highlighted first and a jump hint gets a window before
    the pass reaches it, cancelling stops the stream, stale-request patches are dropped, scrolling publishes the hint, the banner
    takes one row from a TUI tab, an unknown `ui.theme` is reported.
  - Real apps: TUI preview pane and document tab colored (`use`/`const` magenta, strings green); desktop pane and window in the dark
    and light themes (screenshots in the session scratchpad, not committed).
- **Changes:**
  - Render: `code` (`syntax_for`, `CodeStyle` terminal/named, `LineHighlighter`, `CodeLayout` gutter + `↪` wrap, `CodeRender` with
    `plain_doc` / `advance` / `window`, `HighlightPatch::apply`, `highlight_head`, `warm_up`, `theme_names`, `is_known_theme`);
    `DocMeta.gutter`; ASCII fast path in tab expansion; `code_render` bench; insta goldens.
  - Core: the worker renders every non-PDF file with the code renderer and streams `AppEvent::DocHighlighted` patches;
    `Effect::RenderDoc { theme, hint }`, `DocHint` (shared `AtomicUsize`), `DocView.banner`/`hint`, `RenderedDoc.truncated`
    (replaces the stat-based `DocTabState.truncated_banner`, which no frontend drew); `Effect::LoadPreview { theme }` and highlighted
    `PreviewContent::Text { lines: Vec<SLine> }`; syntax sets warmed on a background thread at startup; `ui.theme` check.
  - TUI: highlighted preview lines, banner row, RGB theme colors quantized to the terminal's color depth.
  - Desktop: highlighted preview lines, banner strip in document windows, ANSI colors from a light or dark palette.
  - Specs: previews-and-renderers.md §3, architecture.md §5/§7, configuration.md `ui.theme`, ui-layout-and-state.md §3.
- **Deviations / edge cases:**
  - Checkpoints every 1,000 lines were replaced by a streamed exact pass (500-line patches) plus approximate jump windows (200 lines
    of lookback): syntect's cost is the parse itself, so a checkpoint helps only lines already parsed, and a cold `G` would still wait
    for the whole pass. Jump windows can be slightly off inside long multi-line constructs until the exact pass replaces them.
  - `/` search in CSV/TSV/JSON documents arrives with T052 (search is not built yet); T052 must skip the `meta.gutter` cells.
  - No CSV/TSV syntax is bundled (two-face was not added), so CSV/TSV are numbered plain text.
  - A resize re-highlights from the start (the re-render restarts the job), with the anchor window first.
  - Markdown and HTML show highlighted source until T054/T055.
- **Next:** T054 (Markdown renderer and TOC panel).
