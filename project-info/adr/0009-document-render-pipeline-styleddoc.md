# ADR 0009: Document renderers produce a terminal-agnostic StyledDoc rendered by one viewer

- **Status:** Accepted
- **Date:** 2026-12-18

## Context
FR-4.2 needs Markdown, HTML, PDF and code renderers that share scrolling, search, TOC, paging and export. FR-4.4 (v2.0) puts
two docs side by side.

## Decision
- Each format converter lives in `clifexp-render` and outputs a `StyledDoc { lines, outline, pages, links, meta }` for a given
  width (specs/architecture.md §7).
- A single `DocViewer` widget in the binary handles scroll, search highlight, TOC panel, page jumps and the status line.
- Rendering happens on a worker. A resize triggers a debounced (100 ms) re-render. Scroll stays stable via source-line anchors.
- Code highlighting uses `syntect` with the pure-Rust `fancy-regex` backend (adr/0011).

## Alternatives
- Converting straight to `ratatui::text::Text` inside each renderer: couples the render crate to the UI crate and can't be snapshotted as plain text.
- `termimad` for Markdown: its own layout engine doesn't fit our viewer features (search, TOC).

## Consequences
- The StyledDoc → ratatui mapping is a single small adapter.
- Golden tests compare StyledDoc debug dumps (T053–T056).
