# ADR 0008: Image rendering via ratatui-image with startup protocol detection and halfblock fallback

- **Status:** Accepted
- **Date:** 2026-12-18

## Context
FR-3.2 requires Kitty, Sixel and iTerm2 protocols with a Unicode half-block fallback. Images are drawn inside a floating
overlay over other widgets, and graphics must not leak after the modal closes.

## Decision
- Use `ratatui-image` (`Picker::from_query_stdio` at startup, `StatefulProtocol` per image) with the `image` crate
  restricted to the png/jpeg/gif/webp/bmp decoders.
- Detection runs once after entering the alt screen with a 200 ms timeout. It can be overridden by config/env (specs/previews-and-renderers.md §2.2).
- Decoding and resizing happen on workers. The main thread only renders the prepared protocol state.
- Force halfblocks under tmux by default.
- Overlay cleanup: on close, mark the full frame for redraw (`terminal.clear()` is avoided, but the image area is cleared to `Clear` cells,
  and the protocol's delete sequence is emitted for Kitty). Correctness is verified per protocol in T047.

## Alternatives
- `viuer`: prints directly to stdout and doesn't integrate with ratatui layout and overlays.
- A custom protocol implementation: large effort and duplicates `ratatui-image`.

## Consequences
- The `ratatui-image` version must be kept in lockstep with `ratatui`. Pin both in the workspace and upgrade them together.
