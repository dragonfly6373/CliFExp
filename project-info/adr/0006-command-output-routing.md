# ADR 0006: Command output goes to the status line or a reusable Output tab

- **Status:** Accepted; superseded in part by adr/0021 (2026-12-25): multi-line output goes to the output panel, and the
  Output tab keeps very large results, `:messages`, `:log` and results moved there
- **Date:** 2026-12-18

## Context
The UI has a one-line CLI with no scroll-back area. Commands like `ls -l`, `grep -r`, `find` and `du` print many lines.
The wireframe doesn't specify where output appears (product-scope A7).

## Decision
- 0–1 lines of stdout go to the status line as a transient message. Errors stay until the next key.
- 2 or more lines go to a single reusable **Output** document tab (created on demand, focused automatically,
  content replaced per run, header `$ <command>`). It is a normal `StyledDoc` tab, so scrolling, `/` search and `:export txt` work.
- `:messages` shows the session message history in the Output tab.
- `grep`/`find` result lines carry a `Link { path, line }` so `Enter` opens the target (T058).

## Alternatives
- An expandable bottom output pane (like vim's `:messages` pager): it competes for vertical space and needs its own scroll/focus mode.
- One new tab per command: causes tab explosion.

## Consequences
- Running a multi-line command switches away from the Explorer. `Alt+1` returns. Acceptable, and it matches the "zero-context-switch inspection" goal.
