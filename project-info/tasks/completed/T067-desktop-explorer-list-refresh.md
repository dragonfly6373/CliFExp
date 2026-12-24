# [T067] Desktop Explorer list refresh: comfortable density, rounded selection, SI sizes and friendly dates

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 2.6: Desktop UI Refresh)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: egui 0.38 `ScrollArea::show_viewport`, `Painter::rect_filled` with `CornerRadius`
- **Local Specs & ADRs:** project-info/specs/ui-layout-and-state.md §3, project-info/specs/filesystem-platform.md §4, project-info/specs/configuration.md; project-info/adr/0022-desktop-headerbar-visual-refresh.md (proposed)
- **UI Design Reference:** the PO's GNOME Files screenshot (2026-12-23, described in adr/0022)
- **Depends on:** T066 (theme tokens)
- **Status:** Done (2026-12-24)
- **Touches:** `crates/clifexp-platform/src/meta.rs`, `crates/clifexp-platform/src/config.rs`, `crates/clifexp/src/explorer.rs`, `crates/clifexp/src/ui/explorer.rs`, `crates/clifexp/src/ui/preview.rs`, `crates/clifexp/src/theme.rs`, `project-info/specs/ui-layout-and-state.md`, `project-info/specs/configuration.md`, `project-info/specs/filesystem-platform.md`
- **Builder:** auto
- **Reviewer:** auto

## Objective
Restyle the desktop Explorer list and grid (`crates/clifexp/src/ui/explorer.rs`, `explorer.rs`) to the adr/0022 look:
- taller rows with large coloured icons;
- no stripes or column dividers;
- a rounded inset hover/selection fill;
- SI sizes and friendly relative dates;
- dimmed hidden entries;
- a `ui.density` switch that keeps a compact mode for large folders.

## Acceptance Criteria
- [x] `ui.density = "comfortable" | "compact"` (default `comfortable`: 48 px rows, 30 px icons; `compact`: today's 28 px / 18 px) in configuration.md and `UiConfig`, with tests for parsing and an unknown value
- [x] Rows: no stripes. The hover and cursor fill is a rounded (8 px) rect inset 8 px from the list edges. The cursor row uses the neutral selected fill, plus an accent focus ring while the list has keyboard focus. Filter-match highlight, Git badge pill and symlink suffix are kept
- [x] Column header: no vertical dividers, weak labels, and only the sorted column shows its caret. Click-to-sort behaviour is unchanged
- [x] Sizes: a new `clifexp_platform::meta::format_size_si` (`0 bytes`, `1 byte`, `255 bytes`, `1.5 kB`, `11.9 kB`, `3.1 MB`, `1.0 GB`, decimal 1000 steps) used by the desktop Size column and the preview pane. The TUI keeps `format_size`
- [x] Dates: `Today, HH:MM`, `Yesterday, HH:MM`, a weekday name for 2–6 days ago, `Last week` for 7–13 days, then `18 Dec 2026`. Future dates show the date. The row tooltip keeps the full timestamp
- [x] Hidden entries are drawn dimmed in the list and grid (T044 review note)
- [x] Grid view: rounded tile selection with the same tokens and icons scaled to density
- [x] Virtualization budget still holds: in the 10,002-entry fixture, `G`, `gg`, 200× `j` and continuous wheel scroll stay smooth, and idle CPU is 0 ticks over 10 s
- [x] Unit tests: `format_size_si` table, date buckets with an injected clock and offset, row metrics per density, `reveal_offset` with the new row height. Real-window screenshots in comfortable and compact, dark and light

## Implementation Steps
- [x] `clifexp-platform`: `format_size_si` + tests; `UiConfig.density` + tests
- [x] `explorer.rs`: density metrics, date buckets, size cell via `format_size_si`, hidden dimming flag
- [x] `ui/explorer.rs`: row painting (rounded inset fill, focus ring, no stripes or dividers), header restyle, grid tiles
- [x] `ui/preview.rs`: use SI sizes and the tokens
- [x] Update ui-layout-and-state.md §3 "Desktop Explorer as built"
- [x] Tests, clippy, fmt, perf check, screenshots

## Session Notes & Progress Ledger
### 2026-12-24 (Session 1)
- **Verified:**
  - `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --all-features --locked`,
    `scripts/check-dep-direction.sh`, the `startCheck` restore script and `cargo deny check licenses bans sources` pass.
  - Tests: `meta::tests::format_size_si_uses_decimal_units` (0, 1, 255, 999 bytes, 1.0/1.5/11.9/999.9 kB, the 999,950 → 1.0 MB carry,
    3.1 MB, 1.0 GB, `u64::MAX`), `config::tests::density_parses_both_modes_and_rejects_unknown_values`,
    `explorer::tests::modified_cell_is_relative_in_the_local_offset` (Today, Yesterday, weekday at 2/5/6 days, Last week at 7/13 days,
    a date at 14 days and for a future date, fixed clock and +07:00 offset), `density_sets_row_and_icon_metrics` (including
    `reveal_offset` with 48 px rows), `size_cell` and `meta_rows` with SI sizes, `tiles_per_row` per tile size.
  - Real window on X11 (screenshots in the session scratchpad, not committed): comfortable dark list with hidden files shown (dimmed
    `.git`, `.github`, `.gitattributes`, `.gitignore`), inset rounded selection with the focus ring, weekday dates and SI sizes;
    compact light list with the CLI focused (selected fill, no ring); comfortable dark grid with the tile focus ring; the location entry
    open (no ring).
  - 10,002-entry folder (debug build): `G` shows `file_10000` at the bottom, `gg` then 200× `j` leaves `file_00199` selected and in
    view, 200 real wheel steps (XTEST, 10 ms apart) scroll to row ~332 without moving the cursor and cost 142 CPU ticks over 2 s,
    and idle CPU after settling is 0 ticks over 10 s.
- **Changes:**
  - Platform: `meta::format_size_si`, `config::Density` / `UiConfig.density` (+ default config line).
  - Desktop: `explorer::{Metrics, metrics, HIDDEN_ALPHA}`, weekday / Last week buckets, SI sizes in the Size column and the preview
    pane metadata; `ui/explorer.rs` rows, header, badges and grid tiles restyled with the theme tokens.
  - Specs: ui-layout-and-state.md §3 (Desktop Explorer as built), configuration.md §1.
- **Deviations / edge cases:**
  - The status bar context (`view::size_label`) still uses the binary `format_size`; only the Size column and the preview pane switched,
    as the criteria say.
  - The header keeps its 28 px height in both densities.
  - Smoothness was judged by eye and the CPU numbers above on a debug build; no release-build profile was taken.
- **Next:** Phase 2.6 is complete.
