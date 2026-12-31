# [T126] v1.1 hardening, docs and release

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/desktop-shell-v1.1
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.5: Desktop Shell Additions)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: —
- **Local Specs & ADRs:** project-info/specs/product-scope.md §6, project-info/specs/quality-and-nfr.md; project-info/adr/0026
- **Depends on:** T125, and the v1.0.0 tag (T065)
- **Status:** Completed (2026-12-31, user approved)
- **Touches:** `Cargo.toml`, `Cargo.lock`, `crates/*/Cargo.toml`, `crates/clifexp-engine/fuzz/Cargo.lock`, `README.md`, `docs/**`, `THIRD-PARTY-NOTICES.md`, `scripts/package-release.py` (usage text), `project-info/**`
- **Builder:** auto
- **Reviewer:** auto

## Decision (user, 2026-12-31): v1.1 is released for Linux only
- The release gate means the four Linux targets already in `.github/workflows/release.yml` (`{x86_64,aarch64}-unknown-linux-musl`
  for `clifexp-tui`, `{x86_64,aarch64}-unknown-linux-gnu` for `clifexp`), not six.
- T127 (macOS, Windows, native Wayland file clipboard) stays open and is placed after v1.1.
- The T125 manual OS checks count for Linux only: the user's Linux/X11 + XFCE/portal checks are recorded in the plan
  (Phase 6.5 exit, 2026-12-30). Windows and macOS are T127.

## Objective
Close v1.1:
- re-run the desktop smoke checks;
- update the docs;
- trace the new desktop FRs;
- bump the version to 1.1.0;
- ask the PO to approve the tag.

## Acceptance Criteria
- [x] Linux smoke checks re-run (what can run in the container; what cannot is said); the PO's manual Linux checks from T125
      (clipboard with another file manager, Open With…, Set as Background) cited from the plan. Windows and macOS: T127
- [x] README and generated docs updated (sidebar search and bookmarks, entry menu, shortcuts `Ctrl+X`/`Ctrl+C`/`Ctrl+V`/`Delete`/`Ctrl+Shift+F`, PDF Page view, PDF printing); Linux only, stated plainly
- [x] product-scope §6 traces the v1.1 FRs to tests
- [x] Workspace version 1.1.0 (the release workflow run, which builds and verifies the four Linux targets, is the orchestrator's: open)
- [x] Known issue documented, not fixed: image above the GPU texture limit (README line; backlog task T135)
- [x] The PO approves tagging v1.1.0 (user, 2026-12-31: "release v1.1 Linux only")

## Implementation Steps
- [x] Smoke and manual checks (partly: see ledger)
- [x] Docs and traceability
- [x] Version bump (the release run is the orchestrator's)
- [x] Ask for the release approval

## Session Notes & Progress Ledger
### 2026-12-31 (Claude Code, Sonnet 5.5)
- **Decision recorded:** v1.1 is Linux only (four targets in `release.yml`); T127 stays open after v1.1 (plan, quality-and-nfr §2/§4, T127 status).
- **Changes:**
  - Version 1.0.0 → 1.1.0: `Cargo.toml` (workspace version, four internal pins), `crates/clifexp-render/Cargo.toml` (`clifexp-platform` pin), `Cargo.lock`, `crates/clifexp-engine/fuzz/Cargo.lock`, the usage text of `scripts/package-release.py`. No dependency upgraded.
  - `THIRD-PARTY-NOTICES.md` regenerated (adds hayro and its decoders, brotli, skrifa and others that arrived after v1.0).
  - README: Linux-only wording, desktop features table (Search Home, clipboard, Delete, Ctrl+P), sidebar and bookmarks, entry menu, PDF Page view (desktop and TUI), printing, `Delete` always trashes, known limitations rewritten (PDF, printing, Wayland, tested-on), one-line known issue for images above the texture limit.
  - Generated `docs/` were not edited: the test `the_reference_docs_match_the_help_pages_and_the_default_config` passes, so they already match the keymap (Ctrl+Shift+F, Ctrl+X, Ctrl+V, Delete, Ctrl+P, `:print`, `:trash`, `:page`, `:zoom`, `:rotate`). `Ctrl+C` has no row of its own: the catalogue lists it as "Cancel Job or Clear Message", and it copies only when the file list is focused and no job runs (`update.rs`, `Action::CancelOrClearMessage`). The sidebar and bookmarks are mouse features with no key or command, so they are in the README only.
  - product-scope.md §6: "v1.1 traceability" table; new `scripts/check-traceability.py`.
  - New backlog task T135 (image texture limit and the other T134 leftovers).
- **Verified (real runs, 2026-12-31, Linux x86_64 container):**
  - `cargo fmt --all --check`: ok. `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`: ok.
  - `cargo test --workspace --all-features --locked`: 955 passed, 0 failed, 1 ignored (the real-trash test).
  - `scripts/check-dep-direction.sh`: ok. `scripts/check-links.py`: 12 links in 5 files, ok. `scripts/third-party-notices.py --check`: up to date.
  - `cargo deny --locked check bans licenses sources`: bans ok, licenses ok, sources ok.
  - `scripts/check-traceability.py` on the v1.1 table: 81 cited tests, 0 missing.
  - `scripts/check-terminal-restore.py target/debug/clifexp-tui`: ALL PASS.
  - `scripts/perf-replay.py` (release, `perf-hud`, `clifexp-tui 1.1.0`): replay-10k, 3 runs, p50 1.5–1.6 ms, p99 4.0–4.4 ms, max 5.1–8.2 ms; replay-pdf, 3 runs, p99 2.6 ms (budget 16 ms).
- **Not run:**
  - `scripts/smoke-tui.py`: needs tmux, which is not installed in this container. Last result is T131's 32/32; nothing new is claimed.
  - Desktop checks under Xvfb: no Xvfb, Xorg, Xephyr, openbox or xdotool here. The desktop was not started in T126. Last real-window results are in the T125 and T129 ledgers.
  - The fuzz lockfile could not be re-resolved offline (`libfuzzer-sys` is not in the local registry); only its two `clifexp-*` version lines were edited.
  - No release or musl build, no `check-static.sh`, no `cargo publish --dry-run` (the orchestrator does the release builds). Static TUI size is the T134 figure (13.80 MiB), not re-measured.
  - Windows, macOS, native Wayland, other terminals: T127.
- **User's own Linux checks (cited, not repeated):** plan Phase 6.5 exit, 2026-12-30: Linux X11 + XFCE/portal (Open With…, Set as Background on PNG/JPG/BMP/WebP, clipboard with another file manager); Phase 6.6 exit, 2026-12-30: one print through the portal and one through the CUPS fallback.
- **Open questions:**
  1. Fix for the image texture-limit crash (T135) needs the user's approval; until then v1.1 ships with it, documented in the README.
  2. The first run of `release.yml` (four Linux targets), `ci.yml` and the user's approval of the v1.1.0 tag are open. Nothing was tagged or pushed.
  3. I did not re-run `smoke-tui.py` and the desktop checks; the user may want them run on a machine with tmux and Xvfb before tagging.
- **Next:** user review; then the orchestrator's release builds and the tag.
### 2026-12-31 (orchestrator acceptance)
- **Verified:** 955 tests passed, 0 failed, 1 ignored; clippy, fmt, dependency direction, links, notices, traceability (81 cited, 0 missing)
  and cargo-deny (bans, licenses, sources) ok. Release builds of 1.1.0: static `clifexp-tui` x86_64 13.80 MiB and aarch64 11.99 MiB,
  desktop x86_64 glibc only; `check-static.sh` ok on all three; `cargo publish --workspace --dry-run` packages all six crates.
  `scripts/smoke-tui.py` on the x86_64 musl release binary, on the host with tmux: 32/32.
- **Changed:** the README no longer says that CI builds and tests macOS and Windows; both fail at clippy on the last `main` run.
- **Not run:** the desktop app in a real window (no Xvfb) and the aarch64 desktop build (built by `release.yml`).
- **Closed (2026-12-31):** the user approved T126; moved to `project-info/tasks/completed/` and ticked in
  `project-info/plans/v1.1-desktop-shell.md`. `v1.1.0` is tagged locally on `009fa39`, not pushed. Still open in the v1.1 release
  gate: the `release.yml` run on the four Linux targets, which starts when the tag is pushed.
