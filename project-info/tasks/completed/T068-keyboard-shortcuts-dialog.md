# [T068] Keyboard Shortcuts dialog generated from the live keymap

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 2.6: Desktop UI Refresh)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: egui 0.38 `Modal`/`Area`, `TextEdit::singleline`, `Memory::request_focus`; GNOME HIG "Keyboard shortcuts" window (visual reference only)
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md §2, §6; project-info/specs/command-language.md §5; project-info/adr/0022-desktop-headerbar-visual-refresh.md §9–10 (accepted)
- **UI Design Reference:** the PO's GNOME Files "Shortcuts" screenshots (3 pages) and the ☰ menu screenshot, 2026-12-23, described in adr/0022 §Context. Not stored in the repo.
- **Depends on:** T015 (static keymap tables), T066 (theme tokens, ☰ app menu entry)
- **Status:** Done (2026-12-24)
- **Touches:** `crates/clifexp-core/src/state/**`, `crates/clifexp/src/**`, `project-info/specs/ui-layout-and-state.md`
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
- [x] Shared catalogue in `clifexp-core` (`state/shortcuts.rs`, UI-agnostic):
  - `Action::label()` and `Action::section()`;
  - `shortcut_catalogue()` walks `GLOBAL_BINDINGS`, the per-context binding tables and the chord tables, and merges every key for an
    action into one row (for example `Ctrl+Tab / g t / Alt+.` → "Next Tab");
  - static extras for keys outside `keymap.rs`: desktop zoom `Ctrl` + `+`/`-`/`0`, CLI editing and history keys (T014), `Tab`
    completion (T041), and the adr/0022 additions `Ctrl+L`, `F9`, `Shift+Ctrl+N`, `Alt+Return`, `Ctrl+?`;
  - each row carries its CLI equivalent (`Action::cli_command`)
- [x] Sections in this order: Navigation, Command Line, View, Tabs, Image Viewer, Document, General. Rows follow ui-layout-and-state.md §6. Not-yet-built features (image modal, document tab) carry a weak "coming soon" tag until their tasks land
- [x] A test asserts every `KeyBinding`/`ChordBinding` in every `KeyContext` appears in the catalogue, every bound `Action` has a label, and no two rows show the same key in the same context
- [x] Desktop dialog (`crates/clifexp/src/ui/shortcuts.rs`):
  - a modal card over a dimmed backdrop, about 1000×660 logical px, clamped to 90% of the window, 12–16 px radius, popover surface token and shadow;
  - header: search button on the left, a bold centred "Shortcuts" title, and a round `×` close button on the right;
  - sections: a bold title, then rows of a keycap column (fixed width per column) and a description, with the CLI equivalent in weak monospace on the right;
  - keycaps: rounded 6 px chips with a raised fill and 12 px text. `+` between chord keys and `/` between alternatives are drawn weak; ranges are drawn as `1 ⋯ 9`; arrows and Return use Material glyphs;
  - pages: sections flow into two columns per page (one column under 720 px) and are never split across pages. Numbered round page buttons at the bottom, with the active one filled
- [x] Keyboard and mouse:
  - `Ctrl+?` and the ☰ menu entry open the dialog;
  - `Esc` clears an active search, otherwise closes;
  - `←`/`→` and `PgUp`/`PgDn` change page;
  - `↑`/`↓` and `Tab` move an accent focus ring over the rows;
  - typing any printable character, or clicking search, opens the search field and filters rows across all pages (by description, key name or CLI command) into one flat result list with section headings and an empty state;
  - clicking the page buttons or `×`, or outside the card, works too
- [x] While the dialog is open, app keys don't fire (`:`/`/`/`q` go to the dialog's search). Closing restores the previous focus. `?` keeps opening Help (T057), unchanged
- [x] Pure tests: pagination for given widths and heights, search filtering, keycap tokenizing (`Ctrl+Shift+Tab` → chips), and range collapsing (`Alt+1 … Alt+9` → `Alt + 1 ⋯ 9`). Real-window screenshots of each page, the search state, dark and light, and 1x and 2x go in the session notes

## Implementation Steps
- [x] Core: `state/shortcuts.rs` catalogue + `Action::{label, section}` + coverage tests
- [x] Desktop: `ui/shortcuts.rs` dialog, keycap painter, pagination model in `view.rs`, `UiState.shortcuts` (open, page, query, focus row)
- [x] Input: `Ctrl+?` (`Ctrl+Shift+/`) opens the dialog. The key translator routes keys to the dialog while it is open
- [x] ☰ app menu entry (T066) and ui-layout-and-state.md §1/§6 update
- [x] Tests, clippy, fmt, screenshots

## Session Notes & Progress Ledger
### 2026-12-24 (Session 1)
- **Verified:**
  - `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --all-features --locked`,
    `scripts/check-dep-direction.sh`, the `startCheck` restore script and `cargo deny check licenses bans sources` pass.
  - Core tests (`state::shortcuts`): every binding and chord in every `KeyContext` is in the catalogue, every `Action` has a label, all
    seven sections appear in order, no key shows twice in one scope, `Ctrl+Tab / Alt+. / g t` merge into "Next Tab", desktop extras
    collide with no keymap binding, keycap tokenizing (`Ctrl+Shift+Tab`, `Ctrl++`, `g t`), range collapsing (`Alt+1` … `Alt+9` +
    `Ctrl+1` → `Alt + 1 … 9 / Ctrl + 1`), search by description, key and CLI command.
  - Desktop tests (`shortcuts`): sections and search filtering, two-column pagination that never splits a section, one column below
    720 px, page row order, focus wrap and page clamp. The `input` collision test covers the three `Ctrl+?` chords.
  - Real window on X11 (screenshots in the session scratchpad, not committed): pages 1–3 in dark, page 2 in light, 2x scale
    (`WINIT_X11_SCALE_FACTOR=2`), one column with 7 pages after zooming in, the focus ring after `↓`, search "zoom" (View and Image
    Viewer results), the empty state, `q` typed into the search instead of quitting, `Esc` clearing the search and then closing,
    clicking outside closing, and the status bar still `NORMAL` afterwards.
- **Changes:**
  - Core: `state/shortcuts.rs` (`ShortcutSection`, `ShortcutScope`, `ShortcutRow`, `KeyToken`, `Action::{label, section}`,
    `shortcut_catalogue`, `key_label`, `chord_label`, `split_key`, `key_tokens`, `row_matches`).
  - Desktop: `shortcuts.rs` (pure pagination and focus model), `ui/shortcuts.rs` (card, keycaps, pages, search), `theme::Palette.keycap`,
    `ShellShortcut::Shortcuts` (`Ctrl+?`, `Ctrl+Shift+?`, `Ctrl+Shift+/`), the ☰ menu entry enabled, and the dialog added to the
    keys egui owns.
  - Spec: ui-layout-and-state.md §1 (dialog) and §6 note (catalogue).
- **Deviations / edge cases:**
  - Ranges are drawn as `1 … 9`: `⋯` (U+22EF) is not in egui's default fonts.
  - Alternatives that don't fit the keycap column (45% of the column) wrap onto extra lines; the row grows, and pagination measures
    it.
  - A section taller than the page (one column in a small window) scrolls inside the page instead of being split.
  - The pagination model is in `crates/clifexp/src/shortcuts.rs`, not `view.rs`.
  - The TUI has no dialog; T057 renders the same catalogue in the Help tab.
- **Next:** T067 (Explorer list refresh).
