# ADR 0021: Command output shows in an expandable CLI output panel with result actions

- **Status:** Proposed (user request 2026-12-23; becomes Accepted when T050 starts)
- **Date:** 2026-12-23
- **Supersedes (in part, once accepted):** adr/0006. The status-line rule for 0–1 lines and the sticky errors stay. The
  reusable Output *tab* stops being the default destination for multi-line command output.

## Context
adr/0006 sends every multi-line result to a reusable Output tab, which switches the user away from the Explorer for each
`ls -l`, `grep`, `find` or `du`. The product owner asked (2026-12-23) for the command input to stay a single line by default,
and to grow into a resizable multi-line panel that shows the result in place. Results should be "smart": lines get UI
actions such as copy, open a link or path, and start/stop.

## Decision (proposed)
- The CLI bar shows one input line by default. When a command produces ≥ 2 lines (or `--help`), an **output panel** opens above the
  input line, inside the CLI bar area. Its height can be resized by dragging the top edge (desktop) or with keys (both frontends),
  and the size is remembered for the session. `Esc` or a collapse control returns the bar to one line. The Explorer stays visible.
- The panel keeps the last result (header `$ <command>`), scrolls, and supports `/` search. "Open in tab" moves the result into
  the existing Output tab (kept for `:messages`, `:log`, `:export txt` and very large results).
- Result lines are typed by the producing builtin (`OutputLink` from T037 is the first kind): a path or file:line opens in a tab or
  reveals it in the Explorer; a URL opens in the browser; any line or selection can be copied. Each line shows its actions on
  hover or selection, and the keyboard reaches them as well.
- Start/stop: a running command shows a stop control (the same as Ctrl+C), and a finished one shows a re-run control. Scope to be confirmed with
  the product owner: whether "start/stop service" also means OS service control. That would need a new builtin and an ADR, because
  the charter forbids spawning shells.

## Consequences
- T058 (Output-tab result links) becomes part of T050's actions; it keeps the open-at-line plumbing.
- `CommandOutcome.links` grows into typed result items (path, file:line, URL). Builtins keep producing plain lines plus metadata.
- Both frontends need the panel. The TUI gets a fixed-height variant resized with keys.
