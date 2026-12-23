# [T068] Keyboard Shortcuts dialog generated from the live keymap

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 2.6: Desktop UI Refresh)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: egui 0.38 `Modal`/`Area`, `TextEdit::singleline`, `Memory::request_focus`; GNOME HIG "Keyboard shortcuts" window (visual reference only)
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md §2, §6; project-info/specs/command-language.md §5; project-info/adr/0022-desktop-headerbar-visual-refresh.md §9–10 (proposed)
- **UI Design Reference:** the PO's GNOME Files "Shortcuts" screenshots (3 pages) and the ☰ menu screenshot, 2026-12-23, described in adr/0022 §Context. Not stored in the repo.
- **Depends on:** T015 (static keymap tables), T066 (theme tokens, ☰ app menu entry)
- **Status:** Backlog (added at the user's request, 2026-12-23)
- **Touches:** `crates/clifexp-core/src/state/**`, `crates/clifexp-core/src/lib.rs`, `crates/clifexp/src/**`, `project-info/specs/ui-layout-and-state.md`
- **Builder:** auto
- **Reviewer:** auto

## Objective
A desktop **Keyboard Shortcuts** dialog, opened from the ☰ app menu or with `Ctrl+?`, that looks like the reference:
- a centred rounded card with search, the title and a close button;
- two-column sections of keycap chips and descriptions;
- numbered page buttons.

Its content is generated from the existing `clifexp-core` keymap, so every current shortcut is listed exactly as it works today. No
binding is changed.

## Acceptance Criteria
- [ ] Shared catalogue in `clifexp-core` (`state/shortcuts.rs`, UI-agnostic):
  - `Action::label()` and `Action::section()`;
  - `shortcut_catalogue()` walks `GLOBAL_BINDINGS`, the per-context binding tables and the chord tables, and merges every key for an
    action into one row (for example `Ctrl+Tab / g t / Alt+.` → "Next Tab");
  - static extras for keys outside `keymap.rs`: desktop zoom `Ctrl` + `+`/`-`/`0`, CLI editing and history keys (T014), `Tab`
    completion (T041), and the adr/0022 additions `Ctrl+L`, `F9`, `Shift+Ctrl+N`, `Alt+Return`, `Ctrl+?`;
  - each row carries its CLI equivalent (`Action::cli_command`)
- [ ] Sections in this order: Navigation, Command Line, View, Tabs, Image Viewer, Document, General. Rows follow ui-layout-and-state.md §6. Not-yet-built features (image modal, document tab) carry a weak "coming soon" tag until their tasks land
- [ ] A test asserts every `KeyBinding`/`ChordBinding` in every `KeyContext` appears in the catalogue, every bound `Action` has a label, and no two rows show the same key in the same context
- [ ] Desktop dialog (`crates/clifexp/src/ui/shortcuts.rs`):
  - a modal card over a dimmed backdrop, about 1000×660 logical px, clamped to 90% of the window, 12–16 px radius, popover surface token and shadow;
  - header: search button on the left, a bold centred "Shortcuts" title, and a round `×` close button on the right;
  - sections: a bold title, then rows of a keycap column (fixed width per column) and a description, with the CLI equivalent in weak monospace on the right;
  - keycaps: rounded 6 px chips with a raised fill and 12 px text. `+` between chord keys and `/` between alternatives are drawn weak; ranges are drawn as `1 ⋯ 9`; arrows and Return use Material glyphs;
  - pages: sections flow into two columns per page (one column under 720 px) and are never split across pages. Numbered round page buttons at the bottom, with the active one filled
- [ ] Keyboard and mouse:
  - `Ctrl+?` and the ☰ menu entry open the dialog;
  - `Esc` clears an active search, otherwise closes;
  - `←`/`→` and `PgUp`/`PgDn` change page;
  - `↑`/`↓` and `Tab` move an accent focus ring over the rows;
  - typing any printable character, or clicking search, opens the search field and filters rows across all pages (by description, key name or CLI command) into one flat result list with section headings and an empty state;
  - clicking the page buttons or `×`, or outside the card, works too
- [ ] While the dialog is open, app keys don't fire (`:`/`/`/`q` go to the dialog's search). Closing restores the previous focus. `?` keeps opening Help (T057), unchanged
- [ ] Pure tests: pagination for given widths and heights, search filtering, keycap tokenizing (`Ctrl+Shift+Tab` → chips), and range collapsing (`Alt+1 … Alt+9` → `Alt + 1 ⋯ 9`). Real-window screenshots of each page, the search state, dark and light, and 1x and 2x go in the session notes

## Implementation Steps
- [ ] Core: `state/shortcuts.rs` catalogue + `Action::{label, section}` + coverage tests
- [ ] Desktop: `ui/shortcuts.rs` dialog, keycap painter, pagination model in `view.rs`, `UiState.shortcuts` (open, page, query, focus row)
- [ ] Input: `Ctrl+?` (`Ctrl+Shift+/`) opens the dialog. The key translator routes keys to the dialog while it is open
- [ ] ☰ app menu entry (T066) and ui-layout-and-state.md §1/§6 update
- [ ] Tests, clippy, fmt, screenshots

## Session Notes & Progress Ledger
_No sessions yet._
