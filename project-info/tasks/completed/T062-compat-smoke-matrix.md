# [T062] Terminal/OS compatibility smoke matrix and fixes

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 6: Hardening & Release)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/quality-and-nfr.md, project-info/specs/ui-layout-and-state.md, project-info/specs/previews-and-renderers.md; project-info/adr/0001-rust-ratatui-crossterm-stack.md, project-info/adr/0008-image-rendering-ratatui-image.md
- **Depends on:** T048, T049, T056, T058
- **Status:** Done (2026-12-25), Linux scripted matrix only; every other check skipped for v1.0 by the PO and moved to T127
- **Builder:** auto
- **Reviewer:** auto

## Objective
Run the smoke checklist from quality-and-nfr.md §2 on every terminal in the matrix, file and fix the defects (key reporting, glyph widths, image protocols, Windows paths),
and document the known limitations. Windows Command Prompt (conhost) is a **required** terminal (adr/0014). This needs the user's help for macOS and Windows machines.

## Scope (PO decision 2026-12-25)
Second decision, same day: the remaining Linux checks (the four bullets below) are **skipped for v1.0.0** too and move to
T127; the first `Bench` run stays with T065's CI runs. T062 therefore closes on the scripted Linux matrix in the ledger.

v1.0.0 is released for **Linux only**. Every macOS and Windows item below (terminals, panic restore, HiDPI, conhost, the
carried checks' Windows and macOS parts, and the T060/T061 measurements there) is **deferred to T127** (v1.1 plan) and no
longer blocks this task. T062 closes when the Linux items pass:
- the Linux terminals of quality-and-nfr §2: Alacritty, Kitty, GNOME Terminal by hand, tmux inside Kitty (only GNOME
  Terminal is installed on the build machine);
- the carried desktop checks on GNOME Wayland and KDE, including Wayland fractional scale and mixed-DPI monitors;
- the mouse paths not clicked on X11 (listed in the carried items);
- the first `Bench` workflow run (T060).

## Acceptance Criteria
- [x] A matrix table in the Session Notes with pass/fail per terminal × checklist item, with versions
- [x] Every fail is either fixed (with a regression test where possible) or documented as a known limitation in the README
- [ ] The panic-restore check passes on all 3 OSes (Linux passes; macOS and Windows moved to T127)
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
- [x] Prepare the checklist script and fixtures bundle
- [x] Ask the user for the Linux checks above: skipped for v1.0.0 by the PO (2026-12-25), moved to T127
- [x] Execute, fix, document (Linux scripted matrix)

## Session Notes & Progress Ledger
### 2026-12-25 — Claude Code (Opus 5.5), Linux part
- **Verified (Linux x86_64, Fedora 42, X11, tmux 3.5a; `scripts/smoke-tui.py`, 26 checks each: launch, 10k dir with G/gg,
  filter, cp/mv/rm on screen and on disk, Markdown/HTML/PDF/code tabs, image modal n/p with wrap, resize to 80×24 and back,
  quit with exit code 0):**

  | Binary | Terminal setup | Result |
  |---|---|---|
  | release gnu | TERM=xterm-256color 120×40 (×4 runs) | 26/26 |
  | release gnu | TERM=tmux-256color | 26/26 |
  | release gnu | TERM=screen | 26/26 |
  | release gnu | TERM=linux | 26/26 |
  | release gnu | NO_COLOR=1 | 26/26 |
  | release gnu | COLORTERM=truecolor | 26/26 |
  | release gnu | LANG=C LC_ALL=C (ASCII glyphs) | 26/26 |
  | release gnu | TERM=xterm, started at 80×24 | 26/26 |
  | static musl (zigbuild, zig 0.15.2) | clean env (PATH, TERM, HOME only), xterm-256color | 26/26 |
  | static musl | clean env, TERM=linux, 80×24 | 26/26 |
  | static musl | full env, xterm-256color | 26/26 |
  | static musl | bwrap with an empty root (no /usr, no libc), clear env | launch, Markdown tab, `:q` exit 0 |

  Panic restore on Linux: `scripts/check-terminal-restore.py` ALL PASS (normal quit, panic hook, SIGTERM/SIGHUP/SIGINT, hang-up,
  with and without the kitty keyboard protocol). Static check: `check-static.sh` "static ELF", 10.4 MB (< 15 MB).
- **Defects:** none found. The first run of the script had a wrong HTML needle, the PDF needle is below the fold at 80×24, and
  the gallery sorts `sample.jpg` before `sample.png`; the script was fixed. One capture looked like the modal title and status
  line disagreed (`sample.png` vs `sample.jpg (1/2)`); the output was truncated, and 13 runs plus a manual try did not show
  it again.
- **Changes:** `scripts/smoke-tui.py`; quality-and-nfr.md §2 names it.
- **Open:** every terminal in the matrix other than tmux on Linux (Alacritty, Kitty, GNOME Terminal by hand, WezTerm, iTerm2,
  Terminal.app, Windows Terminal, conhost), the panic restore on macOS and Windows, all desktop HiDPI items, and the carried
  lists above. They need the user's macOS and Windows machines (and a Wayland/KDE session).
- **Next:** the user arranges macOS/Windows time; meanwhile T063.

### 2026-12-25 — Claude Code (Opus 5.5), closing per PO decision
- **Verified:** nothing new; the Linux matrix above is the v1.0.0 evidence.
- **Changes:** none to code. Scope section records the two PO decisions (Linux only; remaining Linux checks skipped).
- **Deviations:** The HiDPI and carried-check boxes stay unticked: none of them were run. T127 owns all of them, along with
  the macOS and Windows panic restore.
- **Next:** T127 (v1.1 plan) when the user has the machines and sessions; T065 for the release.
