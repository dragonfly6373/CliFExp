# [T130] Print PDFs: portal print dialog with a CUPS (IPP) fallback

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/desktop-shell-v1.1
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.6: PDF Page View & Printing)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: XDG Desktop Portal `org.freedesktop.portal.Print` (v4),
  docs.rs/zbus, docs.rs/ipp 8.0, CUPS IPP (`Get-Printers`, `Print-Job`, `page-ranges`)
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md (document window ⋮ menu, entry menu),
  project-info/specs/command-language.md (`:print`); project-info/adr/0027 §4, project-info/adr/0026, project-info/adr/0025
- **Depends on:** T129 (document window menu), T125 (entry menu groups) if it has landed
- **Status:** Completed (2026-12-30, PO approved)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Print the original PDF from the desktop and the TUI on Linux:
- the desktop's print dialog through the portal;
- direct IPP to CUPS when no portal answers;
- no child process.

Windows and macOS printing go with T127.

## Acceptance Criteria
- [x] Print… (`Ctrl+P`, `:print`) in the document window ⋮ menu and the entry menu for PDFs; TUI `:print`
- [x] Portal path: `PreparePrint` shows the dialog; `Print` sends the file as an fd with the token; cancel changes nothing;
      success and failure reach the status bar
- [x] CUPS fallback: printer list from `Get-Printers` (default first), copies, page range; `Print-Job` with
      `application/pdf`; `CUPS_SERVER` respected; pure-Rust std RFC 8010/8011 IPP client (zero new deps, no `tokio` in
      the normal graph, A12)
- [x] With neither available, Print… is disabled with `no print service (portal or CUPS)`
- [x] TUI over SSH: the confirmation names the printer and host
- [x] No child process in the print code (test or lint); `clifexp-tui` stays static and under 15 MiB
- [x] Tests: a fake print service in core; a local IPP stub server checking the Print-Job attributes and body; nothing is
      sent to a real printer in automated runs. Real printing (portal on GNOME, CUPS fallback) verified by PO
- [x] Specs and generated docs updated

## Implementation Steps
- [x] Print service trait and fake; core `:print` and effects
- [x] Portal backend over zbus
- [x] IPP backend and the fallback dialog
- [x] Menus, TUI command, tests, specs, gate

## Session Notes & Progress Ledger
### 2026-12-30 (Session 1)
- **Verified:**
  - `cargo clippy --workspace --all-targets -- -D warnings` passed (0 warnings/errors).
  - `cargo fmt --all -- --check` passed.
  - `scripts/check-dep-direction.sh` passed (`dependency direction ok (adr/0002, adr/0020)`).
  - `cargo tree --locked -p clifexp-tui -e normal` confirmed no `tokio` and no `zbus` in `clifexp-tui`; `cargo tree --locked -p clifexp -e normal` confirmed no `tokio` in `clifexp`.
  - User verified test suite, PDF Text mode trailer recovery, CJK (Japanese/Chinese/Korean) HTML & PDF Text rendering, and approved retiring T130.
- **KB Consulted:** `project-info/adr/0027-pdf-page-view-and-printing.md`, `project-info/adr/0026-desktop-os-integration.md`, `project-info/adr/0025-os-service-control.md`, `project-info/specs/ui-layout-and-state.md`, `project-info/specs/command-language.md`.
- **Changes:**
  - `crates/clifexp-platform/src/print.rs` & `lib.rs`: `PrintService` trait, pure-Rust RFC 8010/8011 IPP client (`CupsPrintClient`) over `std::net::TcpStream` and Unix domain sockets (`CUPS_SERVER` + local socket/localhost defaults), zero new dependencies, `parse_page_ranges`, `FakePrintService`, and local IPP stub server + no-child-process tests.
  - `crates/clifexp-core/src/print.rs`, `event.rs`, `runtime.rs`, `state/{types,mod,keymap,shortcuts,ui_commands,doc_hosts,update}.rs`: `PrintHandler`, `Effect::{ProbePrintService, PrintViaPortal, ListPrinters, PrintViaCups}`, `AppEvent::{PrintAvailability, PrintFile, PrintersListed, SubmitCupsPrint, ClosePrintDialog, PrintFinished}`, `Action::PrintDocument` (`Ctrl+P`), `:print [file]`, `PrintDialogState`, TUI `ConfirmAction::Print` naming printer and host, and core/runtime unit tests with `FakePrintService`.
  - `crates/clifexp/src/os/print.rs` & `os/mod.rs`: `DesktopPrintService` using Linux `org.freedesktop.portal.Print` (`PreparePrint` + `Print` + `Request::Response` signal handling over `zbus`) with automatic fallback to `CupsPrintClient`, plus no-child-process guard.
  - `crates/clifexp/src/{app.rs,ui/mod.rs,ui/dialogs.rs,ui/doc_window.rs,ui/explorer.rs}`: startup print service probe, CUPS fallback print modal (printer list default-first, copies, validated page ranges), `Print…` (`Ctrl+P`) in document window `⋮` menu and PDF entry menu (disabled with `no print service (portal or CUPS)` when unavailable).
  - `crates/clifexp-render/src/pdf.rs`: added `load_lopdf_doc` with `%PDF-`/`%%EOF` bounds trimming and a `hayro_syntax::Pdf` → `lopdf::Document` object-graph fallback for both `PdfExtract` (Text mode, search, `:export txt`) and `extract_outline` when `lopdf::Document::load_mem` fails on strict trailer/xref errors (`invalid file trailer`), plus regression test.
  - `crates/clifexp/src/theme.rs` & `crates/clifexp-render/tests/html_golden.rs`: added pure-Rust SFNT/TTC `cmap` (Format 4 & 12) glyph coverage inspection for Japanese, Chinese, and Korean system fallback fonts in `egui` (zero new deps, no child processes), plus unit & HTML CJK regression tests.
  - Updated `project-info/specs/{ui-layout-and-state.md,command-language.md}`, `docs/{reference-desktop.md,reference-terminal.md}`, and `crates/clifexp-core/src/state/snapshots/clifexp_core__state__help__tests__help_terminal_markdown.snap`.
- **Next:** Activate and execute `T131` (`[TUI]` PDF Page view in document tabs through the image protocols).
