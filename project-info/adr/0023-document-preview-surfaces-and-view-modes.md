# ADR 0023: Document preview surfaces (pane, floating preview, tab, window) and Formatted / Source view modes

- **Status:** Proposed (user request 2026-12-24, before Phase 5; becomes Accepted when the PO answers §Open Questions)
- **Date:** 2026-12-24
- **Amends (once accepted):** adr/0009 (one `DocViewer`, now hosted by four surfaces), FR-4.1 wording (§Open Questions 1),
  `previews-and-renderers.md` §1/§3, `ui-layout-and-state.md` §1/§2/§6, `configuration.md` §1, tasks T051, T054, T055.
- **Desktop only:** the separate window. The TUI gets the same view modes and the tab/overlay behaviour.

## Context
Phase 5 plans two ways to read a document: the floating document preview of `ui-design/png/4_document_preview.png` (dimmed
backdrop, wide card, `CONTENTS` TOC, search, `t open in tab`) and document tabs (FR-4.1). The desktop already has a third place,
the right-hand **preview pane** (T044): for text it shows the first lines in monospace, and Properties (T066) can pin a folder in it.

The PO asked, before Phase 5 starts:
1. to evaluate whether a document preview belongs in the sidebar (the preview pane) or in a floating view;
2. for a new action that opens a document preview in a **new window**;
3. for two view modes for Markdown and HTML: **plain code** (the source) and **formatted** (rendered).

## Evaluation: where a document is read

| Criterion | Preview pane (right sidebar) | Floating preview (overlay) | Tab | New window (desktop) |
|---|---|---|---|---|
| Reading width | 38% of the central area, about 300–550 px. Tables and code blocks wrap badly | About 80% of the viewport, as in the design | Full viewport | Any size, other monitor |
| TOC and search | No room for a TOC, and keys go to the list | TOC panel, `/`, `n`/`N` | Yes | Yes |
| Explorer context | Kept: the list stays usable and the preview follows the cursor | Hidden behind a backdrop until `Esc` | Hidden while the tab is active | Kept side by side |
| Keyboard flow | Scrolling needs mouse or extra keys while focus is on the list | One key in, `Esc` out; same pattern as the image modal | Tab switching | Window switching (OS) |
| Cost | A render on every cursor stop (debounced, so it must be capped) | One render per open | One render, kept | One render, kept |
| Persistence | None (follows the cursor) | None (closes) | Until closed | Until closed |
| TUI | Yes (narrow) | Yes | Yes | No |
| Build effort | Small on top of T051 | T051 as planned | T051 as planned | New: multi-viewport (eframe) |

**Finding.** Neither the pane nor the overlay is enough on its own. The pane is the only surface that keeps the list usable, but
it is too narrow for reading, and making it a full reader (TOC, search, focus switching) would turn it into a cramped second
tab. The overlay is the best reading surface for a quick look and matches the image modal, but it hides the list. So the
surfaces are layered by intent, all hosting the same `DocViewer`:

- **Peek** — the preview pane: a capped, formatted glance at the selected file while browsing.
- **Read** — the floating preview: the main reading surface, opened in one key and closed with `Esc`.
- **Keep** — a tab: promote with `t` to keep a document open next to the Explorer in the same window.
- **Detach** — a separate window (desktop): read while working in the Explorer, or on another monitor.

## Decision (proposed)

1. **One viewer, four hosts.** T051's `DocViewer` gets a per-host `DocView` state (document, view mode, scroll anchor, search,
   TOC visibility) so the pane, the overlay, a tab and a window render the same `StyledDoc` the same way. Moving a document
   from one host to the next (overlay → tab, overlay/tab → window) carries this state, so the reader stays on the same line.

2. **Preview pane = peek.** For Markdown and HTML the pane shows the formatted document at pane width, capped at the first
   64 KB or 400 rendered lines with a weak `Open to read the rest` footer. It renders on the worker behind the existing
   preview debounce. There is no TOC or search in the pane. A small toolbar in the pane header carries the view-mode switch
   (§4) and three actions: **Open preview**, **Open in tab** and **Open in new window**. Code and text keep the current
   plain first-lines preview until T053's highlighter is in place, and then use it.

3. **Floating preview = read.** It is opened by `Enter` on a Markdown, HTML, PDF or code/text file (see §Open Questions 1),
   by `:open <file>`, and by the pane's **Open preview** button. It follows the design (`4_document_preview.png`): `PREVIEW`
   status badge, TOC on the right when the card is at least 720 px wide, footer hints and position. It has its own key
   context, `DocumentPreview`: the document-tab scrolling and search keys, plus `t` open in tab, `w` open in new window,
   `v` switch view mode, `Esc`/`q` close (`Esc` clears an active search first). `:toc` toggles the TOC (in a tab `t` keeps
   toggling it, as today).

4. **View modes: Formatted | Source** for Markdown and HTML only.
   - *Formatted* is the T054/T055 renderer. HTML "formatted" is a text rendering through `html2text` (headings, emphasis,
     lists, tables, links, `[image: alt]`); it is not a browser: no CSS layout, scripts, web fonts, images or remote fetches.
   - *Source* is the T053 code renderer with the Markdown or HTML syntax, line numbers and soft wrap.
   - Switch with a segmented control `Formatted | Source` in every viewer header and the pane toolbar, the `v` key in the
     overlay, tabs and windows, and `:view formatted|source|toggle` (on the focused viewer, or the pane when the Explorer is
     active). Other formats show no switch: code and text are Source only, PDF is Formatted only.
   - Switching keeps the position: `StyledDoc` lines carry their source line (adr/0009 anchors), so the first visible source
     line stays on top. An active search re-runs on the new text. The TOC works in both modes; in Source it jumps to the
     heading's source line.
   - Default: `preview.doc_view = "formatted" | "source"` (default `formatted`). A viewer opened from another one (pane →
     overlay → tab → window) inherits that viewer's mode.

5. **New window (desktop).** `w` in the overlay or a tab, the pane's **Open in new window** button, `Ctrl+Enter` on a
   document in the Explorer, and `:window [file]` open the document in its own OS window titled `<file> — clifexp`.
   - Built with `egui::Context::show_viewport_immediate` (one native viewport per document, rendered in the main thread
     with the app state; eframe's glow backend supports several native viewports on Linux X11/Wayland, macOS and Windows).
     Immediate viewports repaint together with the main window, which is acceptable because idle repaint stays at zero.
   - One window per document: opening the same file again focuses its window. At most 8 windows; the 9th reports an error.
   - From the overlay the overlay closes; from a tab the document **moves** to the window and the tab closes (§Open
     Questions 2). The window has the full viewer (TOC, search, view modes) with the `DocumentPreview` keys, except that
     `q` / `:close` / the OS close button close the window and `t` moves it back into a tab of the main window.
   - Windows close with the main window. A window keeps its snapshot of the file; `r` reloads it.
   - Input: eframe runs `raw_input_hook` for the root viewport only, so key translation for a child window is done inside
     its viewport callback from `ctx.input()`. The first step of the task is a spike that proves this, together with
     focus and close handling on X11, Wayland, Windows and macOS.
   - TUI: `:window` reports `windows are desktop-only` and opens the document in a tab instead; `w` and `Ctrl+Enter`
     are not bound in the TUI.

6. **Keys and commands** (additions only; adr/0022 §9 still holds, and the T068 catalogue picks them up):

   | Where | Key / command | Action |
   |---|---|---|
   | Explorer | `Enter` on a document | Floating preview (images keep opening the image modal) |
   | Explorer (desktop) | `Ctrl+Enter` on a document | Open in new window |
   | Floating preview | `t` / `w` / `v` / `Esc`, `q` | To tab / to new window / switch view mode / close |
   | Document tab | `v` / `w` | Switch view mode / move to new window |
   | Document window | `v` / `t` / `q` | Switch view mode / move to a tab / close window |
   | CLI | `:view formatted\|source\|toggle`, `:window [file]` | As above |

   A coverage test asserts that none of these collides with a binding in the same `KeyContext`. `Space` stays reserved for
   v1.5 selection (T070), so it is not used for the preview.

## Alternatives Considered
- **Sidebar-only reading** (grow the pane into a reader with TOC and search): too narrow, needs focus juggling between list
  and pane, and re-renders on every cursor stop. Rejected; the pane stays a peek.
- **Overlay-only** (pane keeps plain text for documents): the pane would show raw Markdown/HTML source while browsing, which
  is the least readable option at that width.
- **`Enter` keeps opening a tab (FR-4.1 as written) and a new key (`p`) opens the floating preview:** keeps the BRD wording
  and is a valid choice (§Open Questions 1), but makes the quick look a second-class path and differs from images, where
  `Enter` already opens a floating viewer.
- **Deferred viewports** (`show_viewport_deferred`): repaint independently, but their callback must be `Send + Sync`, which
  forces the app state behind locks. Not worth it for read-only viewers.
- **A second process per window:** needs IPC for state and config and breaks the "nothing spawns a process" charter.
- **A web engine (`wry`/WebView) for true HTML formatting:** breaks the static single-binary rule (adr/0011), adds a large
  attack surface, and has no TUI counterpart.

## Consequences
- New key context `DocumentPreview`, the `Overlay::Document` state, `DocView` per host, `preview.doc_view` config key,
  `:view` and `:window` builtins.
- T051 is widened to the four hosts (the window itself is T074). New tasks: **T069** (view modes and the pane peek) and
  **T074** (document windows, desktop). Plan order in Phase 5: T051 → T053 → T054 → T055 → T069 → T052 → T056 → T074, with
  T050 and T057–T059 unchanged.
- The `PREVIEW` badge is used by the floating preview and document windows; tabs keep `VIEWER`.
- Phase 5 exit adds: the view-mode switch keeps the first visible source line, and (desktop) a document window opens,
  reloads, moves back to a tab and closes with the main window.

## Open Questions (PO)
1. `Enter` on a document: **floating preview** (recommended; FR-4.1 becomes "documents open in a floating preview, `t`
   promotes them to a tab, `:tab <file>` opens a tab directly") or **tab** as FR-4.1 says today (then `p` opens the preview)?
2. Opening a window from a tab: **move** the document (recommended; no duplicate) or **copy** it (tab stays)?
3. Default view mode for Markdown and HTML: **Formatted** (recommended) or Source?
