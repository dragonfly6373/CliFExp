# [T064] User documentation and license

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 6: Hardening & Release)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/product-scope.md, project-info/specs/command-language.md, project-info/specs/ui-layout-and-state.md, project-info/specs/configuration.md; project-info/adr/0019-static-link-spike-results.md
- **Depends on:** T057
- **Status:** Done (2026-12-25)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Write the README (install, quick start, screenshots/asciicast), the command reference (generated from the registry where possible, the same source as the help tab), the keymap,
config reference (from `--print-default-config`), known limitations (PDF, terminals, tmux images), and the delete rules: trash first, `trash_fallback`, and **`rm -f` is permanent and not undoable** (adr/0017).
Install instructions cover GitHub Releases and `cargo install clifexp`. Add the license section (`MIT OR Apache-2.0`, files added in T002).

## Acceptance Criteria
- [x] Docs cover every v1.0 command and key; a link check passes
- [x] The rm rules (trash first, fallback prompt, `-f` permanent and not undoable) and the unsupported pipes/redirections are stated prominently
- [x] The README license section matches `LICENSE-MIT`, `LICENSE-APACHE` and the `Cargo.toml` `license` fields
- [x] Third-party notices ship with the binary and the README: libgit2 `COPYING` (GPL-2.0 with the linking exception), zlib, and the BSL-1.0 crates (adr/0019 §3); generated from the dependency graph where possible (for example `cargo about`)

## Implementation Steps
- [x] Generate the command/keymap reference via a small `xtask` (a core test instead, see Deviations)
- [x] Write the README and limitations
- [x] Review with the user (README approved 2026-12-25)

## Session Notes & Progress Ledger
### 2026-12-25 — Claude Code (Opus 5.5)
- **Verified:** `docs/reference-desktop.md` and `docs/reference-terminal.md` are the in-app help pages, which an existing test
  already checks for every key, `:` command, builtin, flag and alias; the new test `the_reference_docs_match_the_help_pages_and_the_default_config`
  fails when a doc is stale. Every README claim was checked against the code and specs (builtin list, keys, `trash_fallback`
  values and prompt text, root guards and `--no-preserve-root`, PDF messages). `scripts/check-links.py`: 12 links in 5 files ok, and
  a broken file and a broken anchor were reported in a negative test. `scripts/third-party-notices.py --check` passes: 581
  shipped crates, 289 distinct license texts, libgit2 COPYING, zlib, OFL and UFL font licences, the Material Symbols note and the
  Boost text. `cargo deny` licenses ok. Full gate: 818 tests passed / 0 failed.
- **Changes:** README.md rewritten (install from Releases and Cargo, quick start, screenshots, "The command line is not a
  shell", "Deleting files" with a warning box, configuration, known limitations, build, license and notices). `docs/` (3
  generated files). `THIRD-PARTY-NOTICES.md`. `scripts/third-party-notices.py`, `scripts/check-links.py`. CI lint job runs both.
  `crates/clifexp-core/src/state/help.rs` test. Spec: quality-and-nfr.md §4.
- **Deviations:** no `xtask` crate: a core test generates and checks the docs (`CLIFEXP_UPDATE_DOCS=1`), which keeps the
  workspace at six crates. No `cargo about` (not installed): the notices script reads `cargo metadata` and the crates' own
  license files. External links (the CI badge and the Releases page) are not fetched here because the URL names the user's
  account; `--external` checks them. No asciicast (the README uses the design screenshots).
- **Needs the user:** review the README wording. The user approved it on 2026-12-25.
- **Next:** T065 release readiness.
