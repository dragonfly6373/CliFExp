# [T126] v1.1 hardening, docs and release

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** dev/init_app
- **Parent Plan:** [project-info/plans/v1.1-desktop-shell.md] (Phase 6.5: Desktop Shell Additions)
- **Canonical KB Docs:** EvolusKB: none applicable. Upstream: —
- **Local Specs & ADRs:** project-info/specs/product-scope.md §6, project-info/specs/quality-and-nfr.md; project-info/adr/0026
- **Depends on:** T125, and the v1.0.0 tag (T065)
- **Status:** Backlog
- **Builder:** auto
- **Reviewer:** auto

## Objective
Close v1.1:
- re-run the desktop smoke checks;
- update the docs;
- trace the new desktop FRs;
- bump the version to 1.1.0;
- ask the PO to approve the tag.

## Acceptance Criteria
- [ ] Desktop smoke checks re-run on Linux; the PO's manual OS checks from T125 (clipboard with another file manager,
      Open With…, Set as Background) recorded for Linux, Windows and macOS
- [ ] README and generated docs updated (sidebar, entry menu, shortcuts `Ctrl+X`/`Ctrl+C`/`Ctrl+V`/`Delete`/`Ctrl+Shift+F`)
- [ ] product-scope §6 traces the v1.1 FRs to tests
- [ ] Workspace version 1.1.0; the release workflow run builds and verifies the six targets
- [ ] The PO approves tagging v1.1.0

## Implementation Steps
- [ ] Smoke and manual checks
- [ ] Docs and traceability
- [ ] Version bump and release run
- [ ] Ask for the release approval

## Session Notes & Progress Ledger
_No sessions yet._
