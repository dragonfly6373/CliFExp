# Spec: Image Modal, Document Renderers, Archives & Data Tables

- **Status:** Living
- **ADRs:** 0020 (Desktop GUI `egui`/`eframe`), 0008 (TUI images), 0009 (doc pipeline), 0010 (PDF)

## 1. File-Type Dispatch

`classify(path) -> OpenTarget`. The extension is checked first (case-insensitive). For unknown extensions, a content sniff
(`infer` crate on the first 8 KB, then a UTF-8/NUL heuristic) decides.

| Target | Extensions | Opens as |
|---|---|---|
| Image | png jpg jpeg gif webp bmp | Floating modal (v1.0) |
| Markdown | md markdown | Doc tab |
| HTML | html htm xhtml | Doc tab |
| PDF | pdf | Doc tab |
| Code/Text | any syntax `syntect` knows (by extension, then first line / shebang); txt log; extensionless text | Doc tab |
| Data | csv tsv json, + parquet in v1.5 | v1.0: syntax-highlighted text tab (readable and searchable, PO-approved A16). v1.5: interactive table tab. Parquet is v1.5 only |
| Archive | zip tar tar.gz tgz 7z (v1.5) | Peek modal (v1.0: info message "archive peek available in v1.5; use `unzip -l` / `tar -tf`") |
| Binary/other | — | Info message with size/type. `:tab`/`:tabnew` reject it with `cannot open binary in a tab` (FR-1.2b) |

Size guards: text > 20 MB → only the first 20 MB is loaded, and a banner says so. Image > 50 MP → refuse with a message.

> **adr/0023 (accepted 2026-12-24; built by T051/T069/T074):** on the desktop, "Doc tab" in this table means a **document
> window**: Markdown, HTML, PDF, code/text and data open in their own OS window (double-click, right-click → Open, `Enter`,
> `:open`, `:tab <file>`), and while the Explorer cursor is on one of them the preview pane shows a capped, formatted peek.
> The TUI keeps document tabs. Markdown and HTML have two view modes, Formatted (§3 renderers, the default) and Source (the
> code renderer), switched with `v` / `:view` and defaulting to `preview.doc_view`.

### 1.1 View modes and the preview-pane peek (as built, T069; PDF Page view added in T129)
- **Which formats switch:** `view_modes(path)` gives Markdown and HTML `Formatted | Source` (`ViewModes::Both`), PDF `Page | Text`
  (`ViewModes::PageAndText`, Page default on desktop, Text default in TUI), and everything else (code, text, data) Source only.
  The switch is drawn only for multi-mode files; `v` or `:view` on a source-only file reports `only source view is available`,
  and a bad argument gives `Usage: :view <formatted|source|page|text|toggle>`.
- **Where the mode lives:** the pane, each document window and each TUI document tab keep their own `ViewMode`. The pane starts in
  `preview.doc_view`; a window or tab opened from the pane starts in the pane's mode. `AppEvent::SetDocView { host, mode }`
  (`host = None` for the pane) carries the desktop switch clicks.
- **Switching in place:** a window or tab re-renders through the document worker at its current width and keeps the first visible
  source line on top (both renderers keep a source line on every display line). In Source mode the TOC lists the same headings, taken
  from the Markdown/HTML events (`markdown::source_outline`, `html::source_outline`) and mapped to source display lines.
- **The pane peek:** `Effect::LoadPreview` carries the pane text width and mode. In Formatted mode Markdown and HTML render with the
  §3 renderers at that width, capped at **400 display lines** (`PREVIEW_MAX_DOC_LINES`), within the 64 KB read cap, as
  `PreviewContent::Document`. Source mode and other text stay highlighted text capped at 200 lines. Stale results drop through the
  preview `ReqSlot`, and a pending forced reload is not cancelled by a later plain refresh of the same file.
- **Pane width:** the desktop measures the pane body in monospace cells and reports `AppEvent::PreviewResized { cols }` when it
  changes. The TUI pane is exactly `preview_pane_columns(width)` (40 %, rounded down) with 3 columns of border and padding
  (`PREVIEW_PANE_CHROME`). A width change re-renders a shown peek.
- **Frontends:** the desktop pane draws the peek in a two-way scroll area (wheel scrolls it, keys stay with the list) with a weak
  `Open to read the rest` button when truncated, and the header holds the `Source | Formatted` switch beside **Open in new window**;
  the window header holds the same switch. The TUI pane shows as many lines as fit and `Open to read the rest (Enter)` when more remain.
- **PDF:** on the desktop the preview pane renders page 1 as a raster image at pane width (`PreviewContent::PdfPage`, T129)
  with *Open to read the rest* when more pages remain; the TUI pane keeps the first-pages text peek (T056). TUI PDF document
  tabs open in Text view by default and switch to Page view with `v` / `:view page` (T131). A view switch runs an active search
  again on the new lines (T052).

## 2. Image Modal (FR-3.1 – 3.4)

### 2.1 Layout
- **Desktop GUI (`clifexp` — ref: `project-info/ui-design/png/2_image_preview.png`):** Dimmed backdrop over the Explorer viewport with a centered floating image canvas, `<` / `>` side navigation arrows, a floating bottom pill toolbar (zoom out, zoom %, zoom in, fit, rotate, fullscreen), and a bottom **thumbnail filmstrip** dock showing sibling images in the folder with key hints (`h / ← previous · l / → next · + zoom in · 0 fit · Esc close preview`) and `i of n` counter. Status bar mode pill switches to `VIEWER` (green).
- **Companion TUI (`clifexp-tui`):** Centered `Block` with title `<filename>` and footer `< Prev (h/p)   i/n   Next (l/n) >`. The image fits inside the modal keeping its aspect ratio.
- **Shared modal state and keys (T047, `clifexp-core`):**
  - `ImageModalState` adds `zoom: Option<u16>` (`None` = fit), `quarter_turns` (0–3, clockwise), `fullscreen` and `thumbnails` (filmstrip pixels by path).
  - Keys inside the modal: `+`/`=` zoom in, `-` zoom out, `0` fit, `r` rotate 90° clockwise, `f` fullscreen. Commands: `:zoom in|out|fit|<10-800>[%]`, `:rotate`, `:fullscreen`
    (they do nothing outside the modal). Zoom steps go to the next multiple of 25 % (from fit 71 % the next step is 75 %), clamped to 10–800 %.
  - The decode target follows the zoom: fit decodes to the oriented view box; a zoom decodes to `source × zoom` (never beyond the source), capped at 8192 px a side.
    Rotation swaps the view box. Opening, cycling or selecting another image resets zoom and rotation.
  - Opening an image while a document tab is active switches to the Explorer tab first.
- **Desktop verified layout (T047, `crates/clifexp/src/ui/image_modal.rs`):**
  - An `egui::Area` at `Order::Foreground` over the central panel: a dark backdrop, the canvas (24 px margin, 128 px filmstrip dock unless fullscreen),
    chevron buttons on both sides, the toolbar pill (zoom out, zoom %, zoom in, fit, rotate, fullscreen) over the bottom of the image, and the dock with
    up to 9 thumbnails (160×120, the current one framed in the accent color; a click selects it), the key hints and `i of n`.
  - Loading shows a spinner. A decode error shows a broken-image icon with the message and hides the toolbar.
  - The frontend reports the canvas size in pixels with `AppEvent::ImageViewport`. Thumbnails are requested with `Effect::DecodeThumbnails` only by the
    desktop (`AppState::image_thumbnails`), outside the decode cache, and are dropped when they leave the filmstrip window.
- **TUI verified layout (T047, `crates/clifexp-tui/src/ui/modal.rs`):**
  - The modal covers `image.modal_percent` of the frame (clamped 10–100, at least 20×8 cells), or the whole frame in fullscreen. A rounded border (plain when ASCII glyphs are on).
  - Body: the image centered in the inner area, `⠋ Loading…` while decoding, the decode error in the error color, `image preview is off (image.protocol = none)`
    for `none`. The `ascii` protocol draws the luminance-ramp renderer (T049).
  - The inner area in pixels (cells × font size) is sent as `AppEvent::ImageViewport` from the draw loop when it changes.

### 2.2 Rendering & Protocol Selection
- **Desktop GUI (`clifexp`, primary — adr/0020):**
  - Images are decoded on a worker thread (`image` crate with features for `png`, `jpeg`, `gif` (first frame), `webp`, and `bmp` only) into RGBA pixel buffers (`egui::ColorImage`), optionally downscaled when larger than the display target, and uploaded as GPU textures (`egui::TextureHandle`) on the UI thread.
  - Verified (T047): the RGBA buffers come from the shared pipeline below. The UI keeps one texture for the current image (rebuilt when the `Arc` changes)
    and one per filmstrip thumbnail. Rotation is done at paint time (`egui::Image::rotate`), zoom by the decode target and clipping to the canvas.
- **Shared decode pipeline (T046, both frontends):**
  - `clifexp_render::image_decode::decode_file(path, target)` reads the file and returns `DecodedImage { width, height, source_width, source_height, rgba }`
    (RGBA8, fitted inside `target` with the aspect ratio kept, never upscaled). The 50 MP guard runs on the header dimensions before any pixel is decoded.
  - JPEG takes a fast path through `zune-jpeg` scaled IDCT (1/8, 1/4 or 1/2, the strongest that still covers the target), then an area-average
    `thumbnail` to the exact size. Other formats (and a JPEG the fast path can't handle) go through `image` (png/jpeg/gif first frame/webp/bmp only).
    Bench: a 24 MP JPEG to fit 1600×900 takes about 183 ms in release (`cargo bench -p clifexp-render --bench image_decode`). The `image`-only path took about 400 ms.
  - `clifexp_core::image::DecodeImageHandler` serves `Effect::DecodeImage { req, path, target }` (answered with
    `AppEvent::ImageDecoded { req, result: Result<Arc<DecodedImage>, String> }`) and `Effect::PrefetchImages { paths, target }` (fills the cache, sends nothing).
    An LRU of 8 entries keyed by `(path, mtime, target)` is shared by both effects. Errors are not cached. `EffectRuntime` cancels the previous
    decode and the previous prefetch when a new one is dispatched (a running decode finishes but its result is dropped by `ReqSlot`).
  - `AppState::image_target` (default 1600×900) is the pixel box the frontend can show. Frontends report it with `AppEvent::ImageViewport { width, height }`,
    and an open modal re-requests the image only when the fitted size changes. Opening or cycling the modal requests the current image and prefetches
    the next and previous ones (without duplicates, nothing for a single image).
  - `ImageModalState` holds `decoded` (pixels), `error` (decode error shown as the modal body, not the status line) and `decoded_size` (the source size, for the status line).
    Turning the pixels into an `egui` texture or a `ratatui-image` protocol is the frontend's job (T047).
  - No terminal graphics protocol detection or escape-sequence cleanup is needed.
- **Companion TUI (`clifexp-tui` only — adr/0008, adr/0014):**
  - `Picker::from_query_stdio()` runs at startup (after entering the alt screen) and detects Kitty, Sixel and iTerm2 support plus the cell size.
  - Overrides: config `image.protocol = "auto|kitty|sixel|iterm2|halfblocks|ascii|none"` and env `CLIFEXP_IMAGE_PROTOCOL`.
  - **ASCII fallback** (adr/0014): luminance-ramp renderer for legacy Windows conhost or `TERM=dumb`/non-UTF-8 locales. Precedence: env > config > tmux rule > ASCII auto rule > picker detection.
  - Verified ASCII behavior (T049):
    - Auto rule (`term_caps::TermEnv::ascii_rule`, pure and tested): `TERM=dumb` always; on Windows, a console whose output code page isn't 65001, or a
      legacy conhost (no `WT_SESSION`, no `TERM_PROGRAM`) whose font isn't TrueType; on Unix, the first non-empty of `LC_ALL`/`LC_CTYPE`/`LANG` without a
      `.UTF-8`/`.utf8` charset (an unset locale counts as `C`, so ASCII). Without a Windows console (mintty, redirected output) only `TERM=dumb` applies.
      The console facts come from `clifexp_platform::console::console_info()` (`GetConsoleOutputCP`, `GetCurrentConsoleFontEx`; the Win32 shim of adr/0002).
    - Color depth (`TermEnv::color_depth`): `NO_COLOR` or `TERM=dumb` → mono; `COLORTERM=truecolor|24bit` or Windows Terminal → truecolor;
      `TERM=*256color*` → 256; otherwise 16. `:messages` gets `terminal: <ascii|unicode> glyphs, <depth>` at startup.
    - Renderer (`crates/clifexp-tui/src/ascii.rs`): one cell per 1×2 pixels (the view box is cells × (1, 2)), alpha blended over black, luminance
      `(54r + 183g + 19b) / 256` mapped to ` .:-=+*#%@`, the foreground quantized to truecolor, the xterm 256 palette (6×6×6 cube or gray ramp,
      whichever is nearer), the 16 ANSI colors without black, or no color. Blank cells keep the background. Rotation and zoom cropping are applied first, and
      the cell grid is cached until the image, zoom, rotation or area changes.
    - Bench (`cargo bench -p clifexp-tui --bench ascii`): building and drawing a 200×60 frame from a 200×120 image takes 0.23 ms (truecolor),
      0.40 ms (256) and 0.63 ms (16); a full 200×60 frame with the fullscreen modal takes 1.0 ms. Budget: 4 ms.
  - tmux: if `$TMUX` is set, force `halfblocks` unless config overrides.
  - Verified behavior (T045, `crates/clifexp-tui/src/image.rs`):
    - `image::resolve` is the pure precedence function. An env value of `auto` (or empty) falls through to the config. An unknown env value is
      ignored with a `:messages` warning (`CLIFEXP_IMAGE_PROTOCOL="x" ignored: expected …`), and parsing is case-insensitive.
    - The query runs only when it is needed: for auto detection, and for a forced `kitty`/`sixel`/`iterm2` (to get the cell size). A forced
      `halfblocks` (config, env or the tmux rule) uses `Picker::halfblocks()` (10×20 px cells). `ascii` and `none` keep no picker.
    - It runs after the first frame is drawn and before the input thread starts, through `Picker::from_query_stdio_with_options` with
      `timeout_ms = 200`. A terminal that never answers costs 199–200 ms, and the picker falls back to halfblocks with the ioctl cell size.
      A query error (I/O) keeps a forced protocol, or uses halfblocks under auto, and adds a warning.
    - `:messages` gets one info line: `image protocol: <name> (<source>[, cell WxH px][, query N ms][, no capabilities reported])`, where
      the source is `detected`, `env CLIFEXP_IMAGE_PROTOCOL`, `config image.protocol`, `tmux`, `ascii auto rule` or `detection failed`.
    - The image-modal status line shows the protocol name after the `W×H` segment (ui-layout-and-state.md).
    - The ASCII auto rule is an input of `resolve`, computed by `term_caps::TermEnv::ascii_rule` (T049).
    - Known limit: a terminal that answers after the 200 ms cap leaves its reply in stdin, and the input thread reads it as keys. Watch for it over slow SSH links in T062.
  - Overlay cleanup (T047): `ImageView` (`crates/clifexp-tui/src/image.rs`) remembers what it drew. When a graphics protocol (kitty, sixel, iterm2)
    image goes away or changes (close, next/previous, resize, zoom, rotate), the draw loop writes `\x1b_Ga=d,d=A,q=2\x1b\\` for Kitty, clears the terminal and redraws.
    Halfblocks needs no cleanup (cells are overwritten).
  - Encoding (T047): with a graphics protocol the protocol state is encoded on a `clifexp-image-encode` thread (`ThreadProtocol`), and a finished
    encode sends `AppEvent::Redraw`. Halfblocks encodes on the UI thread. Rotation and zoom cropping (center of the image) are applied before encoding.
  - Manual per-terminal checks (Kitty, WezTerm/iTerm2, Windows Terminal sixel) are not done: only GNOME Terminal is available here. They move to T062.

### 2.3 Gallery
- `images_in_dir`: image-typed entries of the Explorer cwd in **current sort order, honoring the active filter and hidden toggle**.
- `n`/`p` wrap around. Neighbor images are prefetched (decode i±1) on a worker.
- `Esc` closes the modal and moves the Explorer cursor to the last viewed image.
- Verified behavior (T048, `crates/clifexp-core/src/state/update.rs`):
  - The gallery is the image-typed visible rows of the Explorer (filter, hidden toggle and sort applied) when the image is in the Explorer cwd;
    an image opened from elsewhere (`:open /other/x.png`) is a gallery of one. `n`/`p` (and `→`/`←`, `l`/`h`, `:next`/`:prev`) do nothing in a gallery of one.
  - `ImageModalState::listing` records the Explorer `(filter_gen, entries_gen)`. After every `update()` a change rebuilds the gallery: `/query` typed in the
    modal narrows it live, a reload (`:reload`, sort, hidden, a file operation) adds or drops images. The current image keeps its place when it is still
    listed; otherwise the index is clamped and that image is requested. With no match left the current image stays as a gallery of one.
  - `Esc`, `q` and `:close` move the Explorer cursor to the last viewed image when it is a visible row, and refresh the preview pane.
  - Holding `n`: every press replaces the decode and the prefetch (`EffectRuntime` cancels the previous token, `ReqSlot` drops late results).
    A runtime test with 50 presses over 60 images decodes at most `workers + 3` images and ends on image 50.

### 2.4 Inspector (v1.5) and Diff (v2.0)
- Footer line 2: `W×H · <ColorType> · <file size>`, plus EXIF summary (camera, date taken, exposure, GPS present?) via `kamadak-exif`.
  `i` toggles the full EXIF list in a side panel.
- Zoom: `+`/`-` in 25% steps, `0` = fit, `:zoom <pct>` (10–800). Pan: `Ctrl+h/j/k/l` or `Ctrl+Arrows` in 10% viewport steps (A17). This crops the
  source before encoding.
- `:diffimg` (v2.0): with exactly 2 images selected (or the current one and the next), a split modal with
  synchronized zoom/pan, and the dimension delta shown in the footer.

## 3. Document Renderers (FR-4.2) → `StyledDoc`

All renderers run on a worker, take `(bytes, width)` and produce a `StyledDoc` (architecture.md §7).

| Format | Crate | Rendering rules |
|---|---|---|
| Markdown | `pulldown-cmark` (tables, strikethrough, tasklists, footnotes enabled) | H1 bold+underline+accent, H2 bold+accent, H3+ bold. Emphasis → italic, strong → bold, inline code → reverse/dim bg. Lists with `•`/numbers and nested indent of 2. Tasklist items `☐`/`☑`. Block quotes with `│ ` gutter. Code fences highlighted by `syntect` using the fence language. Tables drawn with box characters, columns shrunk proportionally, cells wrapped. Links shown as `text` underlined and collected in `links` (`:links` lists them in v1.5). Images → `[image: alt]`. Headings → `outline`. |
| HTML | `html5ever` tokenizer → the Markdown layout (T055; was `html2text`) | Map the tags to the same styles as Markdown. Strip `<script>`/`<style>`. Headings → `outline`. Links collected. Never fetch remote resources. |
| PDF | `pdf-extract` (see adr/0010) | Text per page. A form-feed or page boundary becomes `pages[]` start lines with a dim `── page n ──` separator. `:page n` jumps there. `:export txt [path]` writes the plain text (default `<name>.txt` next to the source; confirm on overwrite). Encrypted or failed PDFs → an error tab body with the reason. |
| Code/Text | `syntect` (`default-fancy`, bundled syntaxes + themes, `two-face` for extra syntaxes optional) | Gutter of line numbers (width = digits of max + 1, dim). Highlighting streams from the worker (T053, architecture.md §7): the lines around the anchor first, then 500-line patches; a jump past the highlighted part gets a 200-line window with 200 lines of lookback. Lines longer than the width are soft-wrapped with a `↪` gutter. Tabs expand to 4 after highlighting (Makefile recipes keep their tab). |

Code renderer as built (T053, `clifexp_render::code`): the syntax comes from the file name (`Makefile`), then the extension (any
case), then the first line (shebangs), else Plain Text, which is laid out without highlighting. `ui.theme = "terminal"` (the default)
maps scopes to the 16 ANSI colors: comments 8 italic, strings 2, escapes 6, numbers and constants 3, keywords and storage 5,
functions 4, types 6, tags 4, attributes 3, keys 4, headings 4 bold, inserted/deleted/changed 2/1/3. Any other value names a bundled
truecolor theme (`base16-ocean.dark`, `base16-eighties.dark`, `base16-mocha.dark`, `base16-ocean.light`, `InspiredGitHub`,
`Solarized (dark)`, `Solarized (light)`); its default foreground maps to the host's text color, and an unknown name falls back to
`terminal` with a `:messages` warning. Lines over 16 KB are shown plain. The desktop maps the ANSI colors to a light or dark palette
that follows the window theme. Markdown and HTML in Source view mode render through this renderer as highlighted source.
The preview pane highlights its first lines the same way (no gutter). CSV and TSV have no bundled syntax and show as numbered text.
Measured (`cargo bench -p clifexp-render --bench code_render`, 200k-line Rust file, release): first screen 78 ms, a window at the
end 30 ms, about 12k lines/s for the exact pass.

Plain text (T051, `clifexp_render::text`): `render(text, width)` / `render_lines(lines, width)` expand tabs to stops of 4, replace
other control characters with `U+FFFD`, and hard-wrap at `width` terminal cells (wide characters never split; 0 = no wrap). Every display
line keeps its `source_line`. The Output tab renders its lines with width 0. The document worker reads at most 20 MB (flagging larger
files for the size banner), replaces invalid UTF-8, sets the file name as `meta.title`, renders Markdown in Formatted view mode with
the Markdown renderer (T054), HTML in Formatted view mode with the HTML renderer (T055), PDF with the PDF renderer (T056), and every other file with the code renderer (T053).

PDF renderer as built (T056, `clifexp_render::pdf`, adr/0010):
- **Backend:** `PdfBackend` / `PdfPages` traits; `PdfExtract` opens the bytes with `lopdf` (an encrypted file is tried with the
  empty user password, else `the PDF is encrypted with a password`) and extracts one page at a time with `pdf-extract` 0.12.1
  (`output_doc_page` + `PlainTextOutput`), each call inside `catch_unwind`. Page text is NFKC-normalised (Kangxi radicals and
  presentation forms become plain characters). The whole file is read, up to 256 MB (`PDF is larger than 256 MB`).
- **Layout:** `pdf::layout(pages, width)`: each page starts with a dim centred `── page n ──` rule (its index goes in `pages[]`),
  then its paragraphs re-flowed by the adr/0010 heuristic (a line joins the previous one when that one has no terminal `.!?:;` and
  the line starts lowercase) and word-wrapped (unbroken text such as CJK splits by cells). A page without text shows
  `(no text on this page)`; a page whose extraction failed or panicked shows `(text could not be extracted: <reason>)`. Every page
  failing, a load error or zero pages is an error body. `source_line` counts paragraphs, so the top line survives a resize.
- **Streaming:** the document worker sends a partial `DocRendered` after page 1 and then at most every 400 ms, with the banner
  `Extracting text: page n of N…`; partial results never replace `DocView.source`. After 15 s it stops and the final result keeps
  the pages so far with the banner and warning `Text extraction stopped after 15 s: showing pages 1–n of N`. The final source is the
  extracted page text (`clifexp-pdf-text` snapshot), so a resize re-lays out without extracting again; `r` reloads from the file.
- **Pages and export:** `]` / `[` and `:page <n|+k|-k>` jump to page starts (clamped); the TUI status bar adds `page p/P` and the
  window footer `Page p / P`; documents without pages report `pages are available in PDF documents`. `:export txt [path]` writes
  the document's plain text (separators included) to `<name>.txt` next to the PDF, or to the path (relative to the Explorer
  folder); the Output tab exports to `output.txt` in the Explorer folder. An existing file asks `<path> exists. Overwrite? (y/n)`
  (answered in a document window too, shown in its footer); other documents give
  `export txt is available for PDF documents and the Output tab`. The window `⋮` menu's Export as Text… does the same for PDFs.
- **Pane peek:** PDFs up to 32 MB show their first pages (at most 3, 400 lines, 2 s) formatted in the preview pane, with
  `Open to read the rest` when more pages remain; larger files show their metadata.
- **Quality corpus:** `crates/clifexp-render/tests/fixtures/pdf/README.md` lists 10 files with a pass or limitation note each
  (scanned pages, broken cross-reference tables, form field values and rotated-page line breaks are the known limits).

PDF page rasterizer as built (T128, `clifexp_render::pdf_raster`, adr/0027):
- **Backend:** `PdfRaster` / `PdfRasterDoc` traits beside `PdfBackend`; `HayroRaster` uses `hayro` 0.10.0 (`hayro-syntax`,
  `hayro-interpret`, `vello_cpu` CPU rasterizer, default `embed-fonts` + `embed-cmaps` features). Opening runs inside
  `catch_unwind` (`LoadPdfError::Decryption` maps to `ENCRYPTED`, keeping the v1.0 error). Each document runs page rendering on a
  dedicated worker thread reusing `RenderCache` (reset on panic), guarded by `catch_unwind` and a per-page timeout (default 10 s),
  capping dimensions at 8192 px per side and rotating RGBA pixels losslessly (`PageRotation`). A failed, out-of-range, or timed-out
  page returns `PageRenderResult::Placeholder(PagePlaceholder)` with `"page N could not be drawn"`, hint `"Text view may still work"`,
  and a grey RGBA fallback helper (`to_grey_rgba`).
- **Golden test:** `crates/clifexp-render/tests/pdf_raster_golden.rs` snapshots page 1 at 1× (`text-heavy.pdf`, `cjk.pdf`,
  `rotated.pdf`) via `insta` (dimensions, non-white pixel count, FNV-1a 64-bit hashes of RGBA and PNG bytes, and a 48-column
  grayscale thumbnail).
- **Desktop Page view as built (T129, `clifexp_core::{pdf_raster, state::pdf_view}`, `crates/clifexp/src/ui/pdf_page_view.rs`):**
  - **View modes:** PDF document windows open in `ViewMode::Page` by default on the desktop (`Page | Text` switch in the header,
    `v` / `:view page|text|toggle`), preserving page position when switching between Page and Text views.
  - **Lazy rendering & cache:** `PdfRasterHandler` keeps an LRU cache (`PdfPageCache`) keyed by
    `(path, mtime, page, scale_milli, rotation)` plus an 8-document open handle LRU; its byte budget (256 MB desktop, 64 MB TUI)
    counts every live bitmap, not only its own entries (see *Texture limit and memory bound*). Only visible pages ±1
    (prioritized visible-first) are requested on the worker (`Effect::RenderPdfPages`), never blocking the UI thread; unloaded
    pages show a static loading card and failed pages show the grey placeholder (`page N could not be drawn` + `Text view may
    still work` + a button to switch to Text view). Encrypted PDFs keep the v1.0 error (`the PDF is encrypted with a password`).
  - **Layout, zoom, rotate & navigation:** continuous vertical scroll with 16 pt gaps on a neutral canvas. Zoom modes: Fit Width
    (default), Fit Page, and 25–400% steps (`+`/`=`, `-`, `0` cycles Fit Width / Fit Page, `Ctrl`+wheel, header dropdown,
    `:zoom in|out|fit|width|page|<n>%`), keeping the same page point centered across zoom and capping raster dimensions at
    8192 px per side, at the texture limit and at a quarter of the budget (see *Texture limit and memory bound*). `R` / `:rotate` rotates pages 90° clockwise (`r` stays Reload). Footer shows an editable `Page [ n ] / N`
    box and zoom summary; `]`/`[`, `:page N`, `Home`/`End`, and scroll keys navigate pages.
  - **Outline & thumbnails (`CONTENTS`, `t`):** `clifexp_render::pdf::extract_outline` reads `/Outlines` via `lopdf` (direct
    `/Dest`, `/GoTo` actions, UTF-16BE/UTF-8/Latin-1 titles, named destinations, cycle guards). When present, `CONTENTS` defaults
    to `Outline` with an `Outline | Pages` switcher; without an outline it shows lazy-rendered page thumbnails (`RenderPdfThumbnails`).
    Click or `Enter` jumps to the page.
  - **Search (`/`):** runs on the extracted text layer (`StyledDoc`) in parallel and jumps Page view to each match's page, showing
    `match i/n · Page p` in the find bar. Text view behaves as in v1.0.
  - **Preview pane:** desktop `LoadPreview` renders page 1 at pane pixel width (`PreviewContent::PdfPage`) with `Open to read the rest`;
    the raster obeys the same texture limit and page cap, and the pane's bitmap is counted in the cache's live bytes.
  - **Texture limit and memory bound (T134, `clifexp_core::pdf_raster`, `state::pdf_view`, `ui/pdf_page_view.rs`):**
    - **Texture limit.** No PDF raster (window page, thumbnail, preview-pane page) is uploaded larger than the limit of the viewport
      that shows it. The limit is `ctx.input(|i| i.max_texture_side)` (egui 0.38.1; eframe gives each viewport, root and child,
      the glow painter's `GL_MAX_TEXTURE_SIZE` in its first `RawInput`, so a separate document window reports the real value on
      its first frame; egui assumes 2048 only where no backend reports one, and core uses 2048 until the first report).
      The UI sends it with `DocWindowPdfViewport.max_texture_side` (per window) and `PreviewTextureLimit` (preview pane; the
      effect carries it as `LoadPreview.pdf_max_side`, thumbnails as `RenderPdfThumbnails.max_side`). `clamped_scale_milli(size,
      scale, RasterLimits)` lowers the raster scale to the largest `scale_milli` whose `ceil(side)` stays within the limit (2 px of
      rounding slack) and within the byte cap, so the page is drawn at the largest size that fits and shown at the same on-screen
      size (layout is in logical points). The request key is that capped scale, so a capped page is up to date and is never
      requested again; a changed limit changes the key once and re-renders once. The last guard is `upload_rendered`: a bitmap
      above the limit (rounding, an old cached page, a changed limit) is reduced with `RenderedPage::fitted` (box filter, aspect
      kept) and a malformed bitmap shows `Page N is too large to show`; it never reaches `load_texture`'s assertion.
    - **Budget and page cap.** `B` = 256 MB desktop, 64 MB TUI (`DESKTOP_PDF_CACHE_BYTES`, `TUI_PDF_CACHE_BYTES`). One page or
      thumbnail is at most `B / 4` (64 MB = 4096 × 4096 px desktop, 16 MB TUI), by lowering the scale; the view computes it
      (`PdfViewState::max_page_bytes`) and the worker enforces it again when rendering, without changing the request key.
    - **What is counted.** `PdfPageCache::live_bytes()` = the bytes of every distinct RGBA bitmap that is alive and was handed
      out by the cache or registered by the preview handler: its own LRU entries plus bitmaps that a window, tab, thumbnail list,
      the preview pane or an undelivered event still holds (tracked through `Weak`, so each allocation is counted once).
      Placeholders count 0.
    - **Retention in views.** A view keeps only the visible pages and the ±1 prefetch band (`PDF_PREFETCH_PAGES`), dropped when
      the scroll position changes, before the next request, and only the thumbnails within `PDF_THUMB_KEEP_MARGIN` (4) of the
      visible thumbnail range (all dropped when `CONTENTS` leaves Pages). A page re-rendered at a new zoom keeps showing its old
      bitmap until the new one arrives. Scrolling inside the band neither re-renders nor blanks a page.
    - **Eviction.** On insert, at the start of every render request and on `Effect::TrimPdfCache`, the cache evicts the oldest entries that nobody else holds (`Arc::strong_count == 1`) until
      `live_bytes() ≤ B`. An entry held elsewhere is never evicted and never counted as freed.
    - **The exact bound.** After a trim, `live_bytes() ≤ max(B, P)`, where `P` is the bytes held by views, the preview pane and
      undelivered events. Pages on screen and the prefetch band are never dropped to meet the budget, so when the visible pages
      of several windows exceed `B` the live total is `P` and nothing else. One window holds the visible pages + 2: with at
      most two pages visible that is ≤ 4 pages of `B / 4`, so one window or tab stays within `B`; with more visible pages at the
      cap, or with several windows of large pages, `P` can exceed `B`. During a zoom change a page's old bitmap (still shown) and its new one are both
      in `P`. `update()` sends `Effect::TrimPdfCache` whenever an event
      released a bitmap that a window or tab held (compared before and after the event, so window and tab close, `:tabclose`,
      pruning on scroll without a new request, thumbnails dropped, reload and replacement are all covered and a new path cannot
      forget it), and when a rendered page arrives for a view that is closed or no longer wants it. Nothing is sent when nothing
      was released. After that trim `live_bytes() ≤ max(B, P)` holds with the `P` of that moment, so closing every large window
      returns the total to the budget without another PDF request. A bitmap the preview pane held is counted through a
      weak reference and frees itself when the pane drops it. Not counted: render buffers in flight (about 3 × one page cap per concurrent render: pixmap, RGBA, rotated copy), the
      encoded PDF bytes and open documents, and, in the TUI, the terminal-image encoders' copies.
    - **GPU copies.** The budget does not include GPU textures. Each bitmap a view holds has at most one texture of the same or
      a smaller size (≤ limit² × 4 bytes), plus a short-lived CPU copy during the upload, so GPU memory is bounded by `P` too.
      Textures are released with the bitmap: `PdfWindowTextures::prune` runs every frame, the preview texture is cleared when the
      pane shows anything but a PDF page or is hidden, and a window's textures go when the window closes.
- **TUI Page view as built (T131, `clifexp_core::state::{pdf_view, doc_hosts}`, `crates/clifexp-tui/src/{image.rs, ui/doc.rs, ui/status.rs}`):**
  - **Default & view toggle:** TUI PDF tabs open in `ViewMode::Text` by default (deferring `OpenPdfRaster` until Page view is
    requested) and toggle `Page | Text` with `v` or `:view page|text|toggle`, preserving the current page across switches.
  - **Single-page fitting & image protocols:** `PdfViewState::new_single_page()` shows one page at a time defaulting to `FitPage`
    with zero desktop canvas padding, rendered through the `ImageView` pipeline of adr/0008 (Kitty, iTerm2, Sixel, half blocks,
    or ASCII per the existing startup detection; tmux forces half blocks; `image.protocol = none` shows a hint to use Text view).
    The TUI wires `EffectRuntime::with_handlers(..., TUI_PDF_CACHE_BYTES)` for the 64 MB worker LRU cache (live-byte budget and
    16 MB page cap as in T134), prefetching and keeping `current_page ± 1`; it has no texture limit (8192 px).
  - **Navigation, zoom, scroll, rotate & resize:** `]`/`[` and `:page N` change pages (resetting vertical scroll to the top);
    `+`/`=`/`-`/`0` and `:zoom in|out|fit|width|page|<n>%` zoom (`0` toggles `FitPage` / `FitWidth` or returns from explicit zoom
    to `FitPage`); `j`/`k`/`Ctrl+d`/`Ctrl+u`/`PgDn`/`PgUp`/`gg`/`G` scroll a zoomed page vertically within the tab; `R` /
    `:rotate` rotates 90° clockwise; `/` search jumps to the matching page; `t` displays PDF `/Outlines` when present. Terminal
    resizes report `AppEvent::DocTabPdfViewport`, re-fitting the page and clearing graphics overlays via `ImageView::end_frame()`
    (emitting `KITTY_DELETE_ALL` and terminal clear on graphics protocols) without residue.
  - **Status line:** shows `Page n/N`, the zoom label (e.g. `Fit Page (68%)` or `150%`), rotation when non-zero, and the active
    image protocol. Failed pages show `page N could not be drawn` with `Text view may still work`.
- **Corpus results (T128, 2026-12-30, release build, `cargo run --release --locked -p clifexp-render --example pdf_corpus_measure`):**
  - **ADR 0027 §1 Gate: PASS.** Unencrypted failures: `0 / 9` at 1× and `0 / 9` at 2× (limit `≤ 2`); `encrypted.pdf` kept its v1.0
    error at both scales; 1× median first page `1.95 ms` render-only / `2.03 ms` open+render (limit `< 500 ms`); 2× median first
    page `3.10 ms` render-only / `3.16 ms` open+render; peak RSS (`VmHWM`) `14.8 MiB` across the 1× pass and `38.5 MiB` overall
    through the 2× pass. `hayro` stays the Phase 6.6 renderer (no swap to `pdfium-render`).

  **1× scale:**

  | Fixture | Pages | Failures | Open (ms) | First page (ms) | First+Open (ms) | Median page (ms) | Total (ms) | Page 1 px | Content | Peak RSS (MiB) | Notes |
  |---|---:|---:|---:|---:|---:|---:|---:|---|---|---:|---|
  | `text-heavy.pdf` | 2 | 0 | 0.06 | 3.91 | 3.97 | 2.65 | 5.55 | 612×792 | non-blank | 9.3 | ok |
  | `multi-column.pdf` | 1 | 0 | 0.04 | 2.79 | 2.83 | 2.79 | 2.92 | 612×792 | non-blank | 9.6 | ok |
  | `cjk.pdf` | 1 | 0 | 0.07 | 5.42 | 5.49 | 5.42 | 5.52 | 612×792 | non-blank | 10.5 | ok |
  | `scanned.pdf` | 1 | 0 | 0.02 | 9.56 | 9.58 | 9.56 | 9.60 | 595×841 | non-blank | 14.8 | ok |
  | `encrypted.pdf` | 0 | open error | 0.04 | — | — | — | 0.04 | — | — | 14.8 | the PDF is encrypted with a password |
  | `broken-xref.pdf` | 2 | 0 | 0.08 | 1.95 | 2.03 | 1.25 | 2.62 | 612×792 | non-blank | 14.8 | ok (fallback xref recovery) |
  | `large.pdf` | 320 | 0 | 0.95 | 0.94 | 1.89 | 0.40 | 130.56 | 612×792 | non-blank | 14.8 | ok |
  | `form.pdf` | 1 | 0 | 0.05 | 1.12 | 1.17 | 1.12 | 1.20 | 612×792 | non-blank | 14.8 | ok |
  | `ligatures.pdf` | 1 | 0 | 0.02 | 1.27 | 1.29 | 1.27 | 1.32 | 612×792 | non-blank | 14.8 | ok |
  | `rotated.pdf` | 1 | 0 | 0.05 | 1.46 | 1.51 | 1.46 | 1.55 | 612×792 | non-blank | 14.8 | ok |

  **2× scale:**

  | Fixture | Pages | Failures | Open (ms) | First page (ms) | First+Open (ms) | Median page (ms) | Total (ms) | Page 1 px | Content | Peak RSS (MiB) | Notes |
  |---|---:|---:|---:|---:|---:|---:|---:|---|---|---:|---|
  | `text-heavy.pdf` | 2 | 0 | 0.05 | 7.88 | 7.93 | 5.51 | 11.86 | 1224×1584 | non-blank | 20.4 | ok |
  | `multi-column.pdf` | 1 | 0 | 0.06 | 3.10 | 3.16 | 3.10 | 3.25 | 1224×1584 | non-blank | 20.4 | ok |
  | `cjk.pdf` | 1 | 0 | 0.09 | 7.57 | 7.66 | 7.57 | 7.78 | 1224×1584 | non-blank | 20.4 | ok |
  | `scanned.pdf` | 1 | 0 | 0.04 | 23.38 | 23.42 | 23.38 | 24.11 | 1190×1683 | non-blank | 38.5 | ok |
  | `encrypted.pdf` | 0 | open error | 0.10 | — | — | — | 0.10 | — | — | 38.5 | the PDF is encrypted with a password |
  | `broken-xref.pdf` | 2 | 0 | 0.13 | 6.15 | 6.28 | 3.75 | 7.75 | 1224×1584 | non-blank | 38.5 | ok (fallback xref recovery) |
  | `large.pdf` | 320 | 0 | 0.73 | 1.99 | 2.72 | 1.34 | 445.53 | 1224×1584 | non-blank | 38.5 | ok |
  | `form.pdf` | 1 | 0 | 0.15 | 1.83 | 1.98 | 1.83 | 2.05 | 1224×1584 | non-blank | 38.5 | ok |
  | `ligatures.pdf` | 1 | 0 | 0.04 | 1.83 | 1.88 | 1.83 | 1.98 | 1224×1584 | non-blank | 38.5 | ok |
  | `rotated.pdf` | 1 | 0 | 0.05 | 2.28 | 2.33 | 2.28 | 2.44 | 1224×1584 | non-blank | 38.5 | ok |

Markdown renderer as built (T054, `clifexp_render::markdown::render(text, width, code_style)`): one pass over the `pulldown-cmark`
offset iterator, so every display line keeps the source line it came from (monotonic, for T069). Blocks are separated by one blank
line. Word wrap breaks at spaces and splits a word only when it is wider than the line; the wrap width never goes below 8 cells.
Styles: headings as in the table (accent = ANSI blue), inline code gets the `code` flag plus ANSI yellow (the desktop adds its code
background), strikethrough is `strike`, links are underlined accent text with their cell range in `links`, raw HTML is dim, rules are
`─` across the width (40 cells unwrapped). Lists hang their continuation lines under the text after `• `, `N. `, `☐ ` or `☑ `; quotes
prefix `│ ` on every line, nested in any order with lists. Code fences are indented 2, carry the `code` flag and use the fence
language's syntax (the token or its extension), else plain. Footnote references render as `[label]` and definitions hang after
`[label] `. Tables: each column gets its natural width when it fits; otherwise columns that fit a fair share keep their width and the
rest share the remainder in proportion, never below their longest word (at most 20 cells) unless even that does not fit, and never
below 3 cells; cells wrap inside `│` borders with a `├─┼─┤` rule under the header (bold) and column alignment from the delimiter row.
Tests: README goldens at 60/100/160 columns and a smoke test that renders the 652 CommonMark spec examples (fixture taken from
`pulldown-cmark`'s test suite, MIT; the examples are CC BY-SA 4.0) at widths 0, 1, 8, 40 and 120 without a panic. Code blocks
highlight up to `MAX_HIGHLIGHT_LINES` (2,000) lines per document; later blocks show plain, so a huge page stays fast.

HTML renderer as built (T055, `clifexp_render::html::render(text, width, code_style)`): `html2text` exposes neither headings nor
source positions, so the renderer runs the `html5ever` tokenizer (no tree builder, nothing fetched) and translates its tokens, each
with its line number, into the same events the Markdown layout consumes (`markdown::layout`). HTML therefore gets the Markdown styles,
wrapping, tables, outline and source lines. Mapping: `h1`–`h6` headings; `p`, `div`, `section` and other block tags close the current
paragraph, and text opens one lazily (whitespace collapsed); `ul`/`ol start`/`li` lists (implicit `</li>` handled, tight unless an
item holds a block); `blockquote`; `pre` (with `<code class="language-x">` for the syntax) code blocks; `hr`; `br`; `b`/`strong`,
`i`/`em`/`cite`/`var`/`dfn`, `s`/`del`/`strike`; `code`/`kbd`/`samp`/`tt` inline code; `a href` links; `img` → `[image: alt]`;
`dt` bold. Tables: rows in `thead`, or a first row of only `th`, form the header; implicit `</td>`/`</tr>` are closed; a nested table
flattens into its cell. `script`, `style`, `title`, `template`, `svg`, `math`, `iframe`, `object`, `select` and `textarea` are
skipped (raw-text states for script/style/title/textarea). Measured (`cargo bench -p clifexp-render --bench html_render`, 5 MB page,
release): 782 ms, of which tokenizing is 195 ms.

Search (`/query` in a doc tab): smart-case literal search over the line texts. Matches are highlighted (reverse) and the current match uses the accent style. Status shows `match i/n`.

Search as built (T052):
- **Matching** (`clifexp_render::search::find`): a query with an uppercase letter is case-sensitive, otherwise case-insensitive
  (one-to-one lowercase per character, so offsets stay in characters). Literal, non-overlapping, per display line, across span
  boundaries; a match never spans a wrapped line. The code gutter (`meta.gutter`) is not searched. ASCII lines use a `memchr`
  substring finder. Bench (`benches/doc_search.rs`, 100k lines, release): 7.4 ms case-insensitive, 5.7 ms case-sensitive.
- **State** (`clifexp_core::state::DocSearch`, in every `DocView` and in the Output tab): the query, the matches and the current
  index. A new query starts at the first match on or after the top visible line; a re-render (resize, view switch, reload) runs the
  query again on the new lines. `n` / `N` step with wraparound (`search wrapped to the top` / `search wrapped to the bottom`).
  A current match outside the view scrolls in with a third of the rows above it. Without matches the status reads `no matches`,
  and `Enter`, `n` or `N` report `no matches for <query>`.
- **TUI:** `/` in a document or Output tab searches live in the CLI (prefilled with the current query), `Enter` keeps it, `Esc`
  in the CLI or in the tab clears it. The status bar adds `match i/n`. Matches are reversed; the current one is black on cyan
  (reverse, bold and underlined with `NO_COLOR`). The idle CLI hint in these tabs reads
  `Press : for commands, / to search, n / N for matches`.
- **Desktop windows:** the find bar (`/`) searches as you type and shows `match i/n` (red `no matches`; the arrows are disabled
  without matches); `Enter` / `Shift+Enter` step, `Esc` or `×` close it and clear the search. Matches get an amber background, the
  current one the selection (accent) colours, and the footer adds `match i/n`.

TOC (`:toc` / `t`): in Desktop GUI document windows (ref: `project-info/ui-design/png/6_document_window.png`), a right-hand `CONTENTS` side panel listing `outline` with indentation by level and active section highlight; the preview pane has no TOC; in `clifexp-tui` document tabs, a left side panel (30% width, max 40 columns). While TOC is open, `j/k` or clicks jump to sections, and `Tab` swaps focus between TOC and content.

TOC as built (T054): in a TUI document tab `t` shows the panel and focuses it with the cursor on the section holding the top line;
the document re-renders at the width left beside it (`toc_columns(width)` = 30% capped at 40, separator included). With the panel
focused, `j`/`k`/`↓`/`↑` move the cursor and scroll to that heading, `g`/`G` (`Home`/`End`) go to the first/last heading, `Enter`
jumps and returns focus to the document, `Esc` or `Tab` return focus, and other keys keep their document meaning (`t` hides the
panel). `Tab` in the document focuses a shown panel. Entries indent 2 per level (at most 4 levels), clip with `…`, show the active
section in the accent style and the focused cursor reversed; an empty outline shows `No headings`. Desktop windows show `CONTENTS`
with click-to-jump only; long titles truncate with `…`.

## 4. Archive Peek (v1.5, FR-3.5)

- Modal tree view of the entries (collapsible dirs). Columns: name, size, compressed size (zip), mtime.
- Readers: `zip`; `tar` + `flate2` for `.tar` / `.tar.gz` / `.tgz`; `sevenz-rust2` for `.7z` (list + extract). Large `.tar.gz` is
  listed by streaming. The total entry count is capped at 100k for display, with a "truncated" banner.
- `:extract [dest]` defaults to `./<archive-stem>/` and runs as a command job with zip-slip/tar-slip guards. It is journaled as `Create`.
- `Enter` on a text entry streams it (≤ 5 MB) into a read-only doc tab titled `archive.zip:path/in/archive`.

## 5. Data Table Viewer (v1.5, FR-4.3)

- Parquet (BRD v2.1 FR-4.3, T087): read via the `parquet` crate (arrow-rs) with only the pure-Rust or statically linkable codecs (snappy, gzip, lz4_flex, zstd). It goes behind the cargo feature `parquet` (default on, unless T087 measures a binary-size cost > 5 MB). The column types from the schema drive the sort type, and row groups are read lazily.
- CSV/TSV via `csv` (delimiter sniffed: `,` `;` `\t` `|`; header row assumed, `:header off` toggles). JSON via `serde_json`:
  an array of objects → columns are the union of keys (first 1,000 rows sampled for order); other JSON shapes → a collapsible tree view.
- Virtualized rows and columns. Column width = max(header, p95 of a sample of cell widths), capped at 40. `h/l` move across columns, `H/L` jump a page.
- `:sort <col> [desc]` (by name or 1-based index): a type-aware stable sort (numbers numerically, ISO dates as dates, else natural string order).
- `/query` filters rows (case-insensitive substring across all cells). `col:value` restricts the match to one column. Status shows `rows m/n`.
- Files > 200 MB → only the first 1 million rows are loaded, with a banner.
