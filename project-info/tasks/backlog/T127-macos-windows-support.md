# [T127] Deferred compatibility checks (macOS, Windows, other Linux terminals, Wayland/KDE) and release targets

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.5: Desktop Shell Additions)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: —
- **Local Specs & ADRs:** project-info/specs/quality-and-nfr.md §2 and §4, project-info/specs/product-scope.md (NFR-1, NFR-3,
  NFR-4, R1); project-info/adr/0011, project-info/adr/0014 (conhost required), project-info/adr/0019, project-info/adr/0026
- **Depends on:** T062 (Linux part), T063; access to macOS and Windows machines
- **Status:** Backlog (PO decisions 2026-12-25: v1.0.0 is Linux only, and the remaining Linux checks were skipped too; user decision 2026-12-31: v1.1 is Linux only too, T127 stays open and is placed after v1.1)
- **Builder:** auto
- **Reviewer:** auto

## Objective
The macOS and Windows parts of v1.0's compatibility work were deferred when the PO released v1.0.0 for Linux only. This
task covers:
- running those checks;
- fixing what they find;
- putting the four macOS and Windows targets back into the release.

## Acceptance Criteria
- [ ] The macOS and Windows rows of quality-and-nfr §2 pass the smoke checklist: iTerm2, Terminal.app, Kitty and WezTerm on
      macOS; Windows Terminal and Command Prompt / conhost (required, adr/0014), with code pages 437/1252 and 65001
- [ ] `scripts/check-terminal-restore.py` (or a manual equivalent on Windows) passes on macOS and Windows
- [ ] Every macOS and Windows item in T062's carried lists is checked:
  - T045, T047 and T049 terminal and protocol checks;
  - T066, T074, T054, T069, T056, T058, T059, T050, T123 and T124 desktop checks;
  - Windows 125%/150% and macOS Retina HiDPI;
  - T060 benches, startup and RSS;
  - the T061 replay and HUD.
- [ ] The T125 OS backends and checks on macOS, Windows, and Wayland (adr/0026): implement Win32 `SHOpenWithDialog` / `SystemParametersInfoW` / `CF_HDROP` + `Preferred DropEffect`, macOS `NSWorkspace` / `NSPasteboard` file URLs, and Linux native Wayland MIME file clipboard (`x-special/gnome-copied-files` / `text/uri-list`), then verify clipboard both ways with Finder/Explorer/Wayland file managers, Open With…, and Set as Background
- [ ] The Linux checks skipped for v1.0.0 (T062 Scope): Alacritty, Kitty, GNOME Terminal by hand and tmux inside Kitty;
      the carried desktop checks on GNOME Wayland and KDE, with fractional scale and mixed-DPI monitors; the mouse paths not
      clicked on X11
- [ ] Every failure is fixed, with a regression test where possible, or documented in the README
- [ ] `release.yml` builds `{x86_64,aarch64}-apple-darwin` and `{x86_64,aarch64}-pc-windows-msvc` again, and a dry run passes
      `check-static.sh` (Windows DLL allowlist, macOS `/usr/lib` and `/System` only)
- [ ] README install table and quality-and-nfr §4 list the macOS and Windows archives again; product-scope §6 rows for NFR-1,
      NFR-3 and NFR-4 updated

## Implementation Steps
- [ ] Arrange macOS and Windows machine time with the user
- [ ] Run the checks; fix; document
- [ ] Restore the release targets and docs

## Session Notes & Progress Ledger
_No sessions yet._
