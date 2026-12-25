# [T130] Print PDFs: portal print dialog with a CUPS (IPP) fallback

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.6: PDF Page View & Printing)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: XDG Desktop Portal `org.freedesktop.portal.Print` (v4),
  docs.rs/zbus, docs.rs/ipp 8.0, CUPS IPP (`Get-Printers`, `Print-Job`, `page-ranges`)
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md (document window ⋮ menu, entry menu),
  project-info/specs/command-language.md (`:print`); project-info/adr/0027 §4, project-info/adr/0026, project-info/adr/0025
- **Depends on:** T129 (document window menu), T125 (entry menu groups) if it has landed
- **Status:** Backlog (adr/0027 accepted 2026-12-25)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Print the original PDF from the desktop and the TUI on Linux:
- the desktop's print dialog through the portal;
- direct IPP to CUPS when no portal answers;
- no child process.

Windows and macOS printing go with T127.

## Acceptance Criteria
- [ ] Print… (`Ctrl+P`, `:print`) in the document window ⋮ menu and the entry menu for PDFs; TUI `:print`
- [ ] Portal path: `PreparePrint` shows the dialog; `Print` sends the file as an fd with the token; cancel changes nothing;
      success and failure reach the status bar
- [ ] CUPS fallback: printer list from `Get-Printers` (default first), copies, page range; `Print-Job` with
      `application/pdf`; `CUPS_SERVER` respected; the HTTP client chosen after `cargo deny`, with no `tokio` in the
      normal graph (A12)
- [ ] With neither available, Print… is disabled with `no print service (portal or CUPS)`
- [ ] TUI over SSH: the confirmation names the printer and host
- [ ] No child process in the print code (test or lint); `clifexp-tui` stays static and under 15 MiB
- [ ] Tests: a fake print service in core; a local IPP stub server checking the Print-Job attributes and body; nothing is
      sent to a real printer in automated runs. Real printing (portal on GNOME, CUPS fallback) is a manual check for the PO
- [ ] Specs and generated docs updated

## Implementation Steps
- [ ] Print service trait and fake; core `:print` and effects
- [ ] Portal backend over zbus
- [ ] IPP backend and the fallback dialog
- [ ] Menus, TUI command, tests, specs, gate

## Session Notes & Progress Ledger
_No sessions yet._
