# [T062] Terminal/OS compatibility smoke matrix and fixes

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T062-compat-smoke-matrix
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 6: Hardening & Release)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/quality-and-nfr.md, project-info/specs/ui-layout-and-state.md, project-info/specs/previews-and-renderers.md; project-info/adr/0001-rust-ratatui-crossterm-stack.md, project-info/adr/0008-image-rendering-ratatui-image.md
- **Depends on:** T048, T049, T056, T058
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Run the smoke checklist from quality-and-nfr.md §2 on every terminal in the matrix, file and fix the defects (key reporting, glyph widths, image protocols, Windows paths),
and document the known limitations. Windows Command Prompt (conhost) is a **required** terminal (adr/0014). This needs the user's help for macOS and Windows machines.

## Acceptance Criteria
- [ ] A matrix table in the Session Notes with pass/fail per terminal × checklist item, with versions
- [ ] Every fail is either fixed (with a regression test where possible) or documented as a known limitation in the README
- [ ] The panic-restore check passes on all 3 OSes
- [ ] Desktop HiDPI checks (open after T044, which was tested only on Xvfb at 1x/1.25x/1.5x/2x):
  - Wayland fractional scale (GNOME/KDE);
  - a scale change when the window moves between monitors of different DPI;
  - Windows 125%/150% and macOS Retina;
  - `MIN_WINDOW` (720x480 logical) clamped to the monitor at high scale on small screens.
- [ ] Manual checks carried from Phase 4 (2026-12-24, only GNOME Terminal and no Windows machine were available):
  - T045: Kitty, iTerm2, WezTerm, Windows Terminal and a plain xterm report the expected protocol in `:messages`;
  - T047: per graphics protocol (Kitty, WezTerm/iTerm2, Windows Terminal sixel) open → close leaves no residue, and open → resize re-fits;
  - T049: Windows Command Prompt with code page 437/1252 shows ascii (glyphs and image), with `chcp 65001` and a TrueType font halfblocks.
- [ ] Manual checks carried from Phase 2.6 (2026-12-24, checked only on Linux X11 with xdotool):
  - T066: with `ui.client_decorations = true`, dragging the header moves the window and the window edges resize, on GNOME Wayland,
    KDE, Windows and macOS; the OS light/dark switch flips the palette live.
- [ ] Manual checks carried from Phase 5 (2026-12-24, checked only on Linux X11 with xdotool):
  - T074: document windows on GNOME Wayland, KDE, Windows and macOS: a window opens beside the main window, keys and the find bar
    work inside it, reopening a document focuses its window, `q` / `Ctrl+W` / the OS close button close it, closing the main window
    closes all, and idle CPU stays 0 with two windows open.
  - T054: a Markdown document window with the `CONTENTS` panel on GNOME Wayland, KDE, Windows and macOS (formatted body, panel at
    ≥ 720 px, click-to-jump). Known on Linux X11: emoji such as ✅ draw as a one-cell missing glyph while the layout counts two cells,
    so table borders after them shift; fix with the missing-glyph font work (the ✓ tofu item).
  - T069: the desktop preview-pane peek on GNOME Wayland, KDE, Windows and macOS: it wraps at the pane width without widening the
    pane, the `Source | Formatted` switch in the pane and window headers works, the wheel scrolls to `Open to read the rest` and
    the button opens the window; the document window in the light theme.
  - T056: PDF documents on GNOME Wayland, KDE, Windows and macOS: the pane peek, the window page rules and `Page p / P` footer,
    `]` / `[`, and the overwrite prompt in the window footer; clicking `⋮` → Export as Text… (not clicked on Linux either: the
    checks avoid the mouse) writes `<name>.txt` beside the PDF.
  - T058: the desktop Output page on GNOME Wayland, KDE, Windows and macOS: the result cursor fill, `j`/`k` and Enter opening a
    window centred on the line; clicking a row moves the cursor and double-clicking opens it (not clicked on Linux either).
  - T059: the desktop Settings page on GNOME Wayland, KDE, Windows and macOS (`Cmd+,` on macOS, clicks on the segmented
    buttons and the Zoom combo box), zoom and window size restored at launch on HiDPI and Wayland; TUI emoji and unicode icons in
    common terminals (kitty, WezTerm, GNOME Terminal, Windows Terminal, iTerm2, a CJK locale).
  - T050: the desktop output panel on GNOME Wayland, KDE, Windows and macOS: drag its top edge (the height snaps to whole rows
    and stays for the session), mouse hover buttons `Copy` / `Open` / `Browser`, click and double-click on a line, the title
    buttons, a click outside taking focus away, `Copy All` and `y` reaching the system clipboard (not tried on Linux, to keep the
    user's clipboard), and `o` opening the real default browser. TUI: OSC 52 copies in kitty, WezTerm, GNOME Terminal, Windows
    Terminal, iTerm2 and tmux with `set-clipboard on` (checked only through a detached tmux server), and `o` with no `$BROWSER`.
  - T123: image windows on GNOME Wayland, KDE, Windows and macOS: `w` in the modal, `:window <image>` and `Enter` with
    `image.open_in = "window"` open a window beside the main window; keys, OS fullscreen (`f`), reopening focuses the window, `Esc` /
    `q` / `Ctrl+W` / the OS close button close it, closing the main window closes all, idle CPU 0. Not clicked on Linux either (the
    checks avoid the mouse): right-click → Open in New Window, the pane and pill **Open in new window** buttons, the arrows, the
    filmstrip and the `⋮` menu (Copy Path not tried, to keep the user's clipboard).
- [ ] Checks carried from Phase 6 (2026-12-25, measured only on one Linux x86_64 machine, no CI run):
  - T060: the first `Bench` workflow run (a pull request labeled `perf` and the nightly run on the default branch) passes and
    saves a baseline; `cargo bench` plus `scripts/check-bench-budgets.py` on macOS and Windows, TUI startup and RSS with a 10k
    dir there, results recorded in quality-and-nfr.md §1.
  - T061: `scripts/perf-replay.py` with a release `perf-hud` build on macOS (pty) and, on Windows, a manual `--replay` run in
    Windows Terminal and conhost; the HUD stays readable in each terminal of the matrix.
  - T124: on GNOME Wayland, KDE, Windows and macOS the Settings row Appearance switches the main, document and image windows at
    once and `system` follows an OS light/dark switch live. Not clicked on Linux either: the ☰ menu Style row (System | Dark | Light).

## Implementation Steps
- [ ] Prepare the checklist script and fixtures bundle
- [ ] Ask the user for access to/time on macOS and Windows machines
- [ ] Execute, fix, document

## Session Notes & Progress Ledger
_No sessions yet._
