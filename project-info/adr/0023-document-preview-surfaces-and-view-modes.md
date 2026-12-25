# ADR 0023: Document preview in the preview pane and in document windows, with Formatted / Source view modes

- **Status:** Accepted (PO decisions 2026-12-24, including the TUI behaviour in §Decision 6). Amended 2026-12-25 for image windows (§Amendment 2026-12-25, T123).
- **Date:** 2026-12-24
- **Amends:** adr/0009 (the one `DocViewer` is hosted by the preview pane and by document windows), FR-1.2 / FR-1.2b / FR-4.1
  on the desktop (documents do not open in tabs there; see §Decision 5), `product-scope.md`, `previews-and-renderers.md` §1/§3,
  `ui-layout-and-state.md` §1/§2/§4/§6, `command-language.md` §5, `configuration.md` §1; tasks T051–T058.

## Context
Phase 5 planned two ways to read a document: a floating document preview over the Explorer (the former Pencil page 4, `4_document_preview.png`, removed 2026-12-24,
with `t open in tab`) and document tabs (FR-4.1). The desktop also has a right-hand **preview pane** (T044), which today shows the
first lines of a text file in monospace.

Before Phase 5 the PO asked for an evaluation of the preview pane against a floating view, for a way to open a document in a
**new window**, and for two view modes for Markdown and HTML: **plain code** (Source) and **formatted**. The evaluation
(proposed version of this ADR, commit 1563a3a) compared the pane, a floating view, a tab and a window. The PO then decided:

1. **No floating document view.** When a document gets the Explorer focus, it is previewed in the preview pane.
2. **A double-click on a document, or right-click → Open, opens it in a new preview window.**
3. **No "open in new tab"** for documents.
4. **Formatted** is the default view mode for Markdown and HTML.

## Decision

1. **Two hosts, one viewer.** T051's `DocViewer` renders a `StyledDoc` with a `DocView` state (document, view mode, scroll
   anchor, search, TOC visibility). On the desktop it is hosted by the **preview pane** (a peek that follows the Explorer cursor)
   and by **document windows** (where documents are read). No floating document overlay is built. The image modal (Phase 4) is
   unchanged: images still open in it.

2. **Preview pane.** When the Explorer cursor stops on a document (Markdown, HTML, PDF, code/text, data as text), the pane shows
   it after the existing debounce:
   - Markdown and HTML render in the default view mode at pane width; code, text and data use the T053 highlighter; PDF shows
     the extracted text of its first pages.
   - The render is capped at 64 KB of source or 400 rendered lines, with a weak `Open to read the rest` footer that opens the
     window. It runs on the worker; stale renders are dropped (`ReqSlot`).
   - The pane scrolls with the mouse wheel, and has no TOC or search; keys stay with the Explorer list.
   - A small toolbar in the pane header: the `Formatted | Source` switch (Markdown/HTML only) and **Open in new window**.
   - The pane keeps its current visibility rules (`preview.enabled`, `preview.min_width`, the Preview Pane menu toggle): if the
     user turned it off, focusing a document does not turn it back on.

3. **View modes: Formatted | Source**, for Markdown and HTML only.
   - *Formatted* is the T054/T055 renderer. HTML formatted is a text rendering through `html2text` (headings, emphasis, lists,
     tables, links, `[image: alt]`); it is not a browser: no CSS layout, scripts, web fonts, images or remote fetches.
   - *Source* is the T053 code renderer with the Markdown or HTML syntax, line numbers and soft wrap.
   - Switch with the segmented control in the pane toolbar and the window header, `v` in a window, and `:view
     formatted|source|toggle` (the pane in the main window; in the TUI, the active document tab). Other formats show no switch:
     code and text are Source only, PDF is Formatted only.
   - Switching keeps the position: `StyledDoc` lines carry their source line (adr/0009 anchors), so the first visible source
     line stays on top. An active search re-runs on the new text. The TOC works in both modes; in Source it jumps to the
     heading's source line.
   - Default `preview.doc_view = "formatted" | "source"`, default `formatted`. A window opened from the pane inherits the pane's
     current mode.

4. **Document windows (desktop).** A document opens in its own OS window, titled `<file> — clifexp`, from:
   a double-click on it in the list or grid; right-click → **Open** in the new Explorer entry context menu; `Enter` on it (the
   keyboard equivalent of the double-click); the pane's **Open in new window** button and `Open to read the rest` footer; and
   `:open <file>`, `:tab <file>` and `:tabnew <file>`.
   - Built with `egui::Context::show_viewport_immediate`: one native viewport per document, rendered on the main thread with
     the app state. eframe's glow backend supports several native viewports on Linux X11/Wayland, macOS and Windows. Immediate
     viewports repaint together with the main window, which is acceptable because idle repaint stays at zero.
   - Content follows `ui-design/png/6_document_window.png` and `7_document_window_source_view_and_menu.png`: rich body, right-hand `CONTENTS` TOC when the window is at
     least 720 px wide, search highlights, footer hints `j / k scroll · / find · n / N match · t contents · v view · q close`,
     and `Line l / total · pct%`.
   - Keys (new key context `DocumentWindow`, replacing `DocumentTab` on the desktop): the scrolling keys, `/` opens a find bar
     in the window, `n`/`N`, `t` toggles the TOC, `]`/`[` pages (PDF), `v` switches the view mode, `r` reloads the file,
     `q` or `Ctrl+W` closes the window, and `Esc` clears an active search. A `⋮` menu in the window header has Reload, Export as
     Text…, Copy Path, Show in Explorer and Close.
   - One window per document: opening the same file again focuses its window. At most 8 windows; the 9th reports `too many
     document windows`. Windows close with the main window, without an extra prompt.
   - A window keeps its snapshot of the file until `r`.
   - Main-window commands that act on a document (`:page`, `:export txt`, `:toc`) act on the most recently focused document
     window, or report `no document window is open`.
   - Input: eframe runs `raw_input_hook` for the root viewport only, so key translation for a document window is done inside its
     viewport callback from `ctx.input()`. T074 starts with a spike that proves this, together with focus and close handling,
     on X11, Wayland, Windows and macOS.

5. **No document tabs on the desktop.** The tab bar stays for the Explorer and the app's own pages (Help, Settings). On the
   desktop, `:tab <file>` and `:tabnew <file>` open a document window like `:open <file>`; images still go to the image modal,
   and their error cases (bare forms, unsupported types) are unchanged. `t open in tab` disappears from the design.

6. **TUI (PO confirmed 2026-12-24).** A terminal has one screen and cannot open a second window. The TUI keeps document tabs as
   built (FR-4.1 as written), with the same view modes (`v`, `:view`), and its preview pane gets the same formatted, capped peek.
   A full-screen document view without tabs was considered and not chosen.

7. **Keys and commands** (additions only; adr/0022 §9 still holds, and the T068 catalogue picks them up):

   | Where | Key / command | Action |
   |---|---|---|
   | Explorer (desktop) | `Enter`, double-click, right-click → Open on a document | Open in a document window |
   | Explorer (TUI) | `Enter` on a document | Open in a tab (unchanged) |
   | Document window | `v` / `r` / `t` / `q`, `Ctrl+W` / `Esc` | View mode / reload / TOC / close / clear search |
   | Document tab (TUI) | `v` | View mode |
   | CLI | `:view formatted\|source\|toggle` | View mode of the pane (desktop) or the active document tab (TUI) |

   `Space` stays reserved for v1.5 selection (T070). A coverage test asserts that none of these keys collides with another
   binding in the same `KeyContext`.

## UI Design
Pencil pages 4–7 of `ui-design/PencilDesign.epgz` (exported to `ui-design/png/` and `ui-design/prototype/`) show this
decision: `4_document_in_preview_pane.png` (pane peek, Formatted), `5_source_view_and_file_menu.png` (entry context menu,
pane in Source), `6_document_window.png` (window with find bar and TOC) and `7_document_window_source_view_and_menu.png`
(Source view, `⋮` menu). Page 1 no longer shows document tabs.

## Alternatives Considered
- **Floating document preview (the earlier Phase 5 plan):** best surface for a quick, full-width read, but it hides the list.
  The PO chose the pane for browsing and windows for reading.
- **Document tabs on the desktop:** rejected by the PO; a window can sit beside the Explorer or on another monitor, a tab cannot.
- **A reader in the preview pane (TOC, search, focus switching):** too narrow (about 300–550 px) and re-renders on every cursor
  stop. The pane stays a peek.
- **Deferred viewports** (`show_viewport_deferred`): repaint independently, but their callback must be `Send + Sync`, which
  forces the app state behind locks. Not worth it for read-only viewers.
- **A second process per window:** needs IPC for state and config and breaks the "nothing spawns a process" charter.
- **A web engine (`wry`/WebView) for true HTML formatting:** breaks the static single-binary rule (adr/0011), adds a large attack
  surface, and has no TUI counterpart.

## Consequences
- New: the `DocumentWindow` key context, a document-window registry in core, a `windows_supported` capability that the desktop
  shell sets (the TUI leaves it off, so documents open in tabs there), the `preview.doc_view` config key, the `:view` builtin,
  and an Explorer entry context menu (Open, Properties) on the desktop.
- T051 builds the viewer, `DocView` and the two desktop hosts' common parts; T074 builds the windows and the context menu.
  T069 adds the view modes and the formatted pane peek. T052 (search), T054 (TOC), T056 (`:page`, `:export txt`) and T058
  (result links open at a line) target document windows on the desktop and tabs in the TUI.
- Plan order in Phase 5: T051 → T074 → T053 → T054 → T055 → T069 → T052 → T056, so every renderer is checked in a window. T050
  and T057–T059 keep their places.
- The `PREVIEW` badge is not used for documents; document windows have no status bar. The pane keeps `NORMAL`.
- Phase 5 exit adds: switching the view mode keeps the first visible source line, and (desktop) a document window opens from
  a double-click, from the context menu and from `Enter`, reloads, and closes with the main window.

## Amendment 2026-12-25: image windows (T123, PO decisions)
Decisions 1 and 5 keep images in the image modal. On the desktop an image can now also open in its own **image window**, which
hosts the modal's viewer (canvas, `<`/`>` gallery arrows, zoom/fit/rotate/fullscreen pill and filmstrip):
1. **Opening.** Right-click → **Open in New Window**, the modal's pop-out button (it keeps the gallery position and closes the
   modal), the preview pane's **Open in new window** button for an image, and `:window [<image>]` always open a window.
2. **`Enter`, a double-click and `:open <image>` follow the new `image.open_in` setting** (PO): `"modal"` (default) or `"window"`.
   It is shown in the Settings tab. The TUI ignores it and always uses the modal.
3. **The filmstrip is shown by default** in an image window (PO), as in the modal; `f` (OS fullscreen) hides it as the modal's
   fullscreen does.
4. Image and document windows share the limit of 8 windows (`too many windows`); opening an image that a window shows focuses it.
   The window's keys are the modal's keys plus `Esc`/`q`/`Ctrl+W` to close.
5. T123 amends `configuration.md` §1 (`image.open_in`), `ui-layout-and-state.md` §2/§3/§4/§6 and `command-language.md` §5 (`:window`)
   when it is built.

## Open Questions (PO)
None. The TUI question was answered on 2026-12-24: the TUI keeps document tabs.
