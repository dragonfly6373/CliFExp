# ADR 0021: Command output shows in an expandable CLI output panel with result actions

- **Status:** Accepted (2026-12-25, T050). OS service control: the PO answered yes on 2026-12-25; see adr/0025 (accepted)
- **Date:** 2026-12-23
- **Supersedes (in part, once accepted):** adr/0006. The status-line rule for 0–1 lines and the sticky errors stay. The
  reusable Output *tab* stops being the default destination for multi-line command output.

## Context
adr/0006 sends every multi-line result to a reusable Output tab, which switches the user away from the Explorer for each
`ls -l`, `grep`, `find` or `du`. The product owner asked (2026-12-23) for the command input to stay a single line by default,
and to grow into a resizable multi-line panel that shows the result in place. Results should be "smart": lines get UI
actions such as copy, open a link or path, and start/stop.

## Decision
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

## As built (T050, 2026-12-25)
- `AppState.output_panel` (`OutputPanelState`) holds the last result as an `OutputTabState` without the `$` header, `open`,
  `focused`, the session `height` and a line selection `anchor`. Results over 10 000 lines still go to the Output tab.
- Result items: `OutputLink` (path, file:line) from the builtins, plus `OutputTabState.urls` found in each line. `Enter` opens
  the link first, `o` the web address, so a grep line that quotes an address can reach both.
- The TUI takes the panel rows from the view (`AppState::view_size`), the desktop reports its central area without them.
- Stop and re-run cover CliFExp commands only. The product owner answered on 2026-12-25 that "start/stop service" also means OS
  services such as systemd units; adr/0025 (accepted: Linux and Windows, macOS unsupported, never elevate) and backlog T121/T122 cover that without a shell.
