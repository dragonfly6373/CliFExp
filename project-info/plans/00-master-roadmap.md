# Plan: CliFExp — Master Roadmap (Active)

## 1. Scope & References
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Objective:** Ship a cross-platform, zero-mouse Rust TUI file explorer with an embedded Linux-style CLI, a floating image modal and tabbed document/data readers, in five releases: v1.0 → v1.1 Desktop Shell Additions (PO, 2026-12-25) → v1.5 → v2.0 → v2.5 Remote Extension (BRD v2.1 §6).
- **Input documents:** `input/BRD-v2.1.md` (canonical) and `input/wireframe.md`. `BRD-v2.0.md` and `BRD.md` (v1.0 Draft) are history only.
- **Boundaries:** See specs/product-scope.md §4 (non-goals). No shell spawning, no mouse, no editor. No remote FS before v2.5, and only SFTP + S3 then, plus peer share/sync over SSH/SFTP and a read-only browser share over HTTPS (adr/0024).
- **Knowledge Base References:** EvolusKB has no Rust/TUI coverage (searched 2026-12-18). Authoritative external references are the docs.rs pages for `ratatui`, `crossterm`, `ratatui-image`, `syntect`, `pulldown-cmark`, `html2text`, `pdf-extract`, `git2`, `trash`, `arboard` and `nucleo-matcher`.
- **Associated Specs:** specs/product-scope.md, architecture.md, ui-layout-and-state.md, command-language.md, filesystem-platform.md, previews-and-renderers.md, git-integration.md, configuration.md, quality-and-nfr.md
- **Associated ADRs:** adr/0001 – 0027

## 2. Release Sequence & Critical Path

```
v1.0 MVP  (plans/v1.0-mvp.md)                 Phases 0–6   T001–T065   (incl. T029 VirtualFs, T049 ASCII images)
   │  gate: v1.0 Release Gate (Linux only, PO 2026-12-25: NFRs met on Linux, Linux smoke matrix green)
   ▼
v1.1 Desktop Shell Additions (plans/v1.1-desktop-shell.md)  Phases 6.5–6.6  T125–T131  (adr/0026, adr/0027 PDF page view + print; PO 2026-12-25)
   │  gate: v1.1 Release Gate
   ▼
v1.5 Power CLI & Data Tools (plans/v1.5-power-cli.md)   Phases 7–10  T070–T094   [re-assessed 2026-12-25] (incl. T087 Parquet)
   │  gate: v1.5 Release Gate
   ▼
v2.0 Concurrency & Layouts (plans/v2.0-concurrency-layouts.md)  Phase 11  T100–T109  [provisional]
   │  gate: v2.0 Release Gate
   ▼
v2.5 Remote Extension (plans/v2.5-remote-extension.md)  Phase 12  T110–T119  [provisional]
```

The critical path inside v1.0 is T001 → T002 → T010/T011/T012 → T030 → T032 → T033 → T040 → T051 → T060 → T063 → T065.
The highest-risk items, scheduled early as spikes, are: static linking (T005), graphics protocols in overlays (T045/T047), and PDF quality (T056).

## 3. Release Plans
- [ ] **v1.0 MVP:** plans/v1.0-mvp.md
- [ ] **v1.1:** plans/v1.1-desktop-shell.md (Search Home, Bookmarks, Open With…, OS file clipboard, Set as Background; adr/0026; PDF page view and printing, adr/0027)
- [ ] **v1.5:** plans/v1.5-power-cli.md (re-assessed at T065, 2026-12-25; starts after the v1.0.0 tag)
- [ ] **v2.0:** plans/v2.0-concurrency-layouts.md (tasks are provisional, so re-assess them at the v1.5 gate)
- [ ] **v2.5:** plans/v2.5-remote-extension.md (tasks are provisional, so re-assess them at the v2.0 gate)

## 4. Task ID Convention
- `T0xx`: three digits. Each release plan reserves a range. Gaps are intentional, for tasks inserted during re-assessment.
- Files: `tasks/backlog/T0xx-<slug>.md`. Branch: `task/T0xx-<slug>` (the git repo is created in T001).
- Tasks for v1.5 and v2.0 exist in the backlog because the planning request asked for a full breakdown. Per INSTRUCTIONS §5.3 they are
  **provisional**: before activating any of them, re-validate the scope against what earlier phases established.

## 5. Product Decisions

All product questions are resolved (PO, 2026-12-18) and absorbed into BRD v2.1. See specs/product-scope.md §5 for the decision log.
Name `clifexp`. License `MIT OR Apache-2.0`. Delete semantics per adr/0017. Distribution per adr/0018. Remote scope per adr/0016.
The engineering interpretations A13, A16, A17 and A18 (product-scope §3) were signed off by the PO on 2026-12-18. Nothing is pending.
