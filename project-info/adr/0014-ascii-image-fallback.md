# ADR 0014: Add an ASCII image fallback for legacy consoles (amends ADR 0008)

- **Status:** Accepted
- **Date:** 2026-12-18
- **Amends:** adr/0008 (which stays valid. This ADR adds a fifth rendering mode and an auto-detection rule.)

## Context
The updated BRD draft (input/BRD.md, v1.0 Draft, FR-3.2) asks for an "automatic Unicode half-block/**ASCII** fallback for standard
terminals (like default Windows Command Prompt)". This item was adopted on top of BRD v2.0 (specs/product-scope.md §0).
`ratatui-image` provides Kitty, Sixel, iTerm2 and halfblocks, but no ASCII renderer. A legacy Windows console running a
non-UTF-8 output code page, or a raster font, can't show `▀`, so halfblocks turn into garbage.

## Decision
- Add the protocol value `ascii`: a luminance-ramp renderer (` .:-=+*#%@`) with per-cell foreground color quantized to the
  available palette (truecolor → 256 → 16 → monochrome). It is implemented in the binary as a small `StatefulWidget`. Its
  input is the same pre-resized `DynamicImage` the T046 worker produces, at 1×2 pixels per cell.
- Auto rule, evaluated after `Picker` detection and before the user overrides:
  - Windows: if `GetConsoleOutputCP() != 65001` (UTF-8), or the host is legacy conhost (`WT_SESSION` unset and no
    `TERM_PROGRAM`) **and** the font can't be confirmed, use `ascii`. Windows Terminal is unaffected.
  - Unix: if `TERM` is `dumb`, or the locale charset (`LC_ALL`/`LC_CTYPE`/`LANG`) is not UTF-8, use `ascii`.
- Precedence (highest first): env `CLIFEXP_IMAGE_PROTOCOL` > config `image.protocol` > tmux rule > ASCII auto rule > picker detection.
- The whole UI follows the same rule. When ASCII mode is active for images because the charset isn't UTF-8, borders switch to
  `+-|` (`ratatui::symbols::border::PLAIN` is replaced by an ASCII set) and the `↪`/`•`/`☐` glyphs fall back to ASCII equivalents.

## Alternatives
- Halfblocks only: breaks FR-3.2 as worded in the draft for Command Prompt with legacy code pages.
- An external ASCII-art crate (e.g. `artem`): pulls a CLI-oriented dependency for about 80 lines of logic.

## Consequences
- New task T049. The smoke matrix (T062) adds the Windows Command Prompt (conhost) as a **required** terminal instead of best effort.
- Detection heuristics can be wrong. The override is always available and is documented in the README.
