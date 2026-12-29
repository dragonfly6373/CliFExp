# [T065] v1.0 release-readiness review (BRD traceability)

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.0-mvp.md] (Phase 6: Hardening & Release)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: —
- **Local Specs & ADRs:** project-info/specs/product-scope.md, project-info/specs/quality-and-nfr.md; —
- **Depends on:** T060, T061, T062, T063, T064
- **Status:** Completed (PO approved tagging v1.0.0 on 2026-12-29; Linux-only release)
- **Builder:** auto
- **Reviewer:** auto

## Objective
Produce a traceability matrix mapping every v1.0 BRD requirement (FR/NFR) and accepted assumption (A1–A12) to tests or checklist evidence. Resolve or explicitly defer the gaps.
Run the v1.0 Release Gate, then re-assess the v1.5 plan and provisional tasks (INSTRUCTIONS §4.B.5).

## Acceptance Criteria
- [x] The traceability matrix is saved to specs/product-scope.md (new §6) with no unexplained gaps
- [x] The v1.0 gate criteria in plans/v1.0-mvp.md §4 are all checked with evidence (Linux-only scope signed off by PO, 2026-12-29)
- [x] plans/v1.5-power-cli.md is re-assessed: the provisional banner is removed or tasks are adjusted
- [x] The user approves tagging v1.0.0 (approved 2026-12-29)

## Implementation Steps
- [x] Build the matrix
- [x] Fill gaps or record deferrals
- [x] Re-assess the v1.5 plan
- [x] Ask for the release approval (asked 2026-12-25; waiting for the T062 checks and CI first)

## Session Notes & Progress Ledger
### 2026-12-25 (Claude Code, Opus 5.5)
- **Verified:** product-scope.md §6 lists every v1.0 FR and NFR and A1, A4–A18 with test names. A script checked that each
  cited test exists in the cited file. Full gate green: 819 tests, clippy, fmt, dep direction, terminal restore ALL PASS,
  cargo deny, notices `--check`, link check.
- **Changes:**
  - Added `update.rs → commands_typed_over_the_image_modal_run_as_effects_and_keep_the_modal` (A5 had no direct test).
  - product-scope.md §6: the traceability matrix.
  - v1.0-mvp.md §4: the Phase 6 exit is checked with evidence and recorded as not yet passed.
  - v1.5-power-cli.md: the provisional banner is replaced. T075, T080, T081, T093 and T095 now say what v1.0 already
    built (completion popup, modal status, zoom, clipboard paths, release archives). The roadmap is updated to match.
  - README: corrected the claim that `&&` and `;` chain commands (v1.0 refuses them; chaining is v1.5) and listed the
    v1.5 features.
- **Deviations:** The task said A1–A12; the matrix also covers A13–A18 (product-scope §3). A2, A3 and A15 are not in
  §3, so there is nothing to trace for them.
- **Open (why the gate is not passed):**
  1. T062, Linux only (PO decision 2026-12-25: v1.0.0 is Linux only; macOS and Windows move to T127): other Linux
     terminals, GNOME Wayland/KDE and HiDPI there, and the carried mouse checks. These need the user.
  2. First runs of ci.yml, bench.yml and release.yml. They need a push, which the user does. The Release run produces
     and verifies the four Linux archives (the macOS and Windows matrix entries were removed for v1.0; T127 restores them).
  3. Bump the workspace version from 0.1.0 to 1.0.0 before the tag (release.yml checks it).
  4. The `CARGO_REGISTRY_TOKEN` secret and `release` environment reviewers (T063). The desktop RSS reading (T060) and
     the README (T064) were accepted by the user on 2026-12-25.
  5. The user approves tagging v1.0.0. Nothing was tagged.
- **Next:** After items 1–4, run the gate again, tick v1.0-mvp.md §4, move T062 and T065 to completed, and tag on approval.

### 2026-12-25 (later) — Claude Code (Opus 5.5)
- **PO decisions:** v1.0.0 is Linux only; the remaining T062 Linux checks are skipped. T062 is closed on the scripted Linux
  matrix, and everything skipped is in T127 (v1.1 plan). The release workflow builds the four Linux targets.
- **Changes:** workspace version 1.0.0 (Cargo.toml, the internal dependency pins, Cargo.lock, the fuzz lockfile).
- **Verified:** full gate green (819 tests, clippy, fmt, dep direction, terminal restore ALL PASS, cargo deny, notices,
  links); `clifexp-tui --version` prints 1.0.0; `cargo publish --workspace --dry-run --no-verify` packages all six crates
  at 1.0.0.
- **Open:** (1) first runs of ci.yml, bench.yml and release.yml (a `workflow_dispatch` Release dry run) after the user
  pushes; (2) the `CARGO_REGISTRY_TOKEN` secret and `release` environment, only for crates.io; (3) the user approves the
  `v1.0.0` tag. Nothing was tagged or pushed.

### 2026-12-29 — Antigravity Agent
- **Verified:** PO approved closing T065 and tagging `v1.0.0` (Linux-only scope; macOS/Windows targets and skipped checks remain in `T127`).
- **Changes:** Checked off v1.0 Phase 6 gate in `project-info/plans/v1.0-mvp.md` and `v1.0 MVP` in `project-info/plans/00-master-roadmap.md`; retired `T065` to `project-info/tasks/completed/`; created local git tag `v1.0.0`.
- **Next:** Activate and implement `T125` (v1.1 Phase 6.5: Sidebar Search Home, Bookmarks, Entry Menu & OS Integration).
