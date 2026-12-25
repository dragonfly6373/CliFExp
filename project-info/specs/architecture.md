# Spec: Application Architecture

- **Status:** Living
- **ADRs:** 0002 (workspace), 0003 (concurrency), 0004 (state/update), 0005 (command engine), 0009 (doc pipeline), 0015 + 0016 (VirtualFs, remote extension), 0020 (Desktop GUI `egui`/`eframe` + `clifexp-tui`)

## 1. Workspace Layout

```
CliFExp/
├── Cargo.toml                  # [workspace], shared lints, profile.release (lto, strip, codegen-units=1)
├── rust-toolchain.toml
├── crates/
│   ├── clifexp-platform/       # VirtualFs trait + LocalFs, path normalization, hidden attrs, metadata formatting, trash, clipboard shims
│   ├── clifexp-engine/         # lexer, parser, AST, expansion, builtins, FsOp journal. UI-agnostic.
│   ├── clifexp-render/         # file classification + format → StyledDoc converters (md, html, pdf, code, text). UI-agnostic.
│   ├── clifexp-core/           # shared UI-agnostic AppState, TabSet, ExplorerState, CliState, pure update(), WorkerPool, Effect handlers
│   ├── clifexp/                # primary Desktop GUI binary (eframe/egui): window shell, Explorer table, preview pane, CLI bar, GPU image modal, DocViewer
│   └── clifexp-tui/            # companion TUI binary (ratatui/crossterm): terminal lifecycle, TUI widgets
└── tests/fixtures/             # sample trees, docs, images (small, committed; see its README.md)
# Benches live in the crate that owns the code (crates/<crate>/benches/, e.g. clifexp-platform/benches/smoke.rs),
# because the root is a virtual workspace (T004).
```

Dependency direction (strict, enforced by review):
`clifexp` (desktop) and `clifexp-tui` → `clifexp-core`, `clifexp-engine`, `clifexp-render` → `clifexp-platform`.
`clifexp-platform`, `clifexp-engine`, `clifexp-render`, and `clifexp-core` must not depend on `eframe`, `egui`, `ratatui`, or `crossterm`.

## 2. Runtime Topology

- **Desktop GUI (`clifexp`, `eframe`/`egui`, T043):** the eframe app (`CliFExpApp`) runs on the main GUI thread and owns `AppState` and GPU textures (`egui::TextureHandle`). Each frame does the following:
  - `raw_input_hook` takes the keyboard events out of egui's raw input and turns them into `AppEvent`s (`clifexp::input::KeyTranslator`). egui widgets never see keys, so the core keymap stays the only key handler.
  - `App::logic` drains those key events and the `crossbeam_channel::Receiver`, runs pure `update()`, and dispatches the `Effect`s through `EffectRuntime`.
  - `App::ui` draws the panels from `&AppState`. Panels never mutate state: clicks become intent events (`AppEvent::Action`, `Navigate`, `SelectTab`, `CloseTab`, `SelectRow`, `OpenRow`, `SetSort`, `SetPreviewEnabled`, `Key`), which go through `update()` after the frame, followed by a repaint.
  - The central panel's size is reported as `AppEvent::Resize(cols, rows)` in cell units. The width is the whole central panel (list plus preview) in 8 px columns. The rows are the list body below its 28 px header, in 28 px rows, plus `EXPLORER_CHROME_ROWS`. This is so `ExplorerState::visible_rows()` and the preview width gate work unchanged.
  - The Explorer list owns its pixel scroll offset (`egui::ScrollArea::show_viewport`). Only the visible rows are laid out. The core's `ExplorerState.scroll` is not used for drawing. When the cursor, filter or listing changes, the list scrolls the least it needs to show the cursor (`clifexp::explorer::reveal_offset`), or centres the cursor after a cwd change. Wheel scrolling never moves the cursor.
  - `main()` reads the local UTC offset with `time::UtcOffset::current_local_offset()` before any thread starts, because it is unsound on Unix once threads exist. It falls back to UTC. The Modified column and the preview use it.
- **Desktop repaint bridge:** workers send on the sender of a `RepaintBridge` (`clifexp::bridge`). Its single forwarding thread moves each event to the app channel and then calls `egui::Context::request_repaint()`. When nothing is posted, nothing repaints.
- **Desktop timers:** the desktop has no tick thread. `clifexp::timers::next_wake()` takes the earliest of message expiry, pending-chord expiry, preview debounce, and (only while jobs run) `last_tick + TICK_INTERVAL`. The app sends `AppEvent::Tick` when that deadline has passed, and schedules `request_repaint_after()` for the next one. An idle window uses 0 CPU ticks (measured in T043).
- **Desktop window close:** a close request goes through `Action::Quit`. When it opens the confirm overlay (jobs running), the close is cancelled with `ViewportCommand::CancelClose`. `should_quit` sends `ViewportCommand::Close`, and `on_exit` shuts down the runtime.
- **Desktop scale on X11:** winit only reads `Xft/DPI` and ignores the GTK window scale (XFCE/GNOME "Window Scaling 2x"), so the GUI
  came out at half the size of GTK apps such as Thunar. Before eframe starts, `clifexp::scale::detect_x11_scale()` reads XSETTINGS
  (`x11rb`, pure-Rust connection; already in the graph through winit) and computes the GTK scale
  `window scale × (Gdk/UnscaledDPI or Xft/DPI) / 96 × GDK_DPI_SCALE`, where `GDK_SCALE` overrides `Gdk/WindowScalingFactor`. It is clamped to
  0.5–4 and handed to winit as `WINIT_X11_SCALE_FACTOR` (the only `unsafe` in the binary: `set_var` in `main` before any thread starts).
  Nothing is set when the window scale is 1 and `GDK_DPI_SCALE` is unset, under Wayland, or when the user already set `WINIT_X11_SCALE_FACTOR`.
  egui's zoom (Ctrl +/−/0, "Zoom 100%") stays relative to that scale. Windows, macOS and Wayland get the scale from winit directly.
- **App icon:** the source is `crates/clifexp/assets/icon/clifexp.svg` (dark tile, accent-blue folder, white `>` prompt, orange cursor).
  `scripts/render-icons.sh` renders `png/clifexp-{16…512}.png` and `clifexp.ico`. `clifexp::icon::window_icon()` embeds the 256 px PNG as the
  window icon (`_NET_WM_ICON` on X11, the taskbar icon on Windows). `assets/linux/clifexp.desktop` (`Icon=clifexp`, `StartupWMClass=clifexp`)
  is for packaging (T063). Wayland shows the icon only through the installed desktop file and `app_id`.
- **Companion TUI (`clifexp-tui`, `ratatui`/`crossterm`):** Uses the same `AppEvent` channel and `WorkerPool`, plus a detached `crossterm` input thread and 250 ms tick thread. The input thread converts each `crossterm::event::KeyEvent` to `KeyInput` (`clifexp_tui::input::key_input`) before sending `AppEvent::Key`.

```
 ┌──────────────┐   AppEvent   ┌────────────────────────────┐   Effect    ┌─────────────────┐
 │ input thread │ ───────────▶ │  main thread (UI owner)    │ ──────────▶ │ worker pool     │
 │ crossterm    │              │  loop {                    │             │ (std threads)   │
 │ event::read  │              │   ev = rx.recv_timeout()   │ ◀────────── │ dir scan, git,  │
 └──────────────┘              │   effects = update(&mut s) │  AppEvent   │ cmd exec, doc   │
 ┌──────────────┐   Tick       │   spawn(effects)           │             │ render, image   │
 │ tick timer   │ ───────────▶ │   if dirty { draw(&s) }    │             │ decode          │
 └──────────────┘              │  }                         │             └─────────────────┘
                               └────────────────────────────┘
```

- One `crossbeam_channel::unbounded::<AppEvent>()`. Senders are cloned into the input thread, the tick thread and the workers.
- The main thread is the **only** owner of `AppState` and the only one that touches the terminal.
- Rendering happens only when `state.dirty` is set. The tick is 250 ms and exists only for spinners and status-message expiry.

## 3. Core Types (contract)

```rust
pub enum Focus { Viewport, Cli(CliMode) }          // CliMode::{Command, Filter}
pub enum Overlay { None, Image(ImageModalState), Confirm(ConfirmState), /* v1.5 */ Archive(..), Palette(..) }

pub struct AppState {
    pub focus: Focus,
    pub tabs: TabSet,                 // tabs[0] is always Explorer; active: usize (0-based)
    pub explorer: ExplorerState,      // cwd, entries, cursor, scroll, filter, selection (v1.5), git badges
    pub overlay: Overlay,             // modal stack depth 1 in v1.0
    pub cli: CliState,                // buffer, cursor, history, history_idx
    pub status: StatusLine,           // transient message (level, text, expires_at), job indicators
    pub config: Config,
    pub dirty: bool,
    pub should_quit: bool,
}

pub enum AppEvent {
    Key(KeyInput), Resize(u16, u16), Paste(String), Tick,
    DirLoaded { req: ReqId, path: PathBuf, result: Result<Vec<Entry>, FsError> },
    GitStatus { root: PathBuf, statuses: GitStatusMap, branch: Option<String> },
    CommandDone { req: ReqId, line: String, outcome: CommandOutcome },
    ConfirmRequest { req: ReqId, request: PromptRequest, reply: ReplyTx },   // T033 prompt round-trip
    DocRendered { host: DocHost, req: ReqId, result: Result<RenderedDoc, String> },   // T051, host since T074
    DocHighlighted { host: DocHost, req: ReqId, patch: HighlightPatch },               // T053 streamed highlighting
    DocWindowFocused(DocWindowId), DocWindowClosed(DocWindowId),                       // T074 desktop window intents
    DocWindowKey { id, key }, DocWindowResized { id, cols, rows }, DocWindowScroll { id, lines },
    DocWindowFind { id, query }, DocWindowAction { id, action }, DocWindowReveal(DocWindowId),
    ImageDecoded { req: ReqId, result: Result<Arc<DecodedImage>, String> },   // T046
    ImageViewport { width: u32, height: u32 },                                 // T046: frontend image pixel box
}

pub enum Effect {
    LoadDir { req: ReqId, path: PathBuf, show_hidden: bool },
    LoadGit { path: PathBuf },
    RunCommand(CommandRequest),                // T033: { req, line, cwd, home, show_hidden, config }
    CancelCommands,
    RenderDoc { host: DocHost, req: ReqId, path: VPath, width: usize, mode: ViewMode,
                snapshot: Option<Arc<[u8]>>, theme: String, hint: DocHint },   // T051; host, snapshot T074; theme, hint T053
    DecodeImage { req: ReqId, path: PathBuf, target: (u32, u32) },   // T046
    PrefetchImages { paths: Vec<PathBuf>, target: (u32, u32) },
    Quit,
}
```

Frontend intent events (T043) let a mouse-driven UI reuse the pure `update()`:
`AppEvent::Action(Action)` dispatches any keymap action (toolbar buttons, menus). `AppEvent::Navigate(PathBuf)` loads a directory
(breadcrumbs, sidebar places); it accepts an absolute path, a cwd-relative path or `~`, and switches to the Explorer tab.
`AppEvent::SelectTab(TabId)` and `AppEvent::CloseTab { id }` cover tab clicks.
T044 adds the Explorer mouse intents:
- `AppEvent::SelectRow(row)` moves the cursor to a visible row and schedules the debounced preview. When the CLI has focus, focus returns to the viewport: an active filter is kept, as with Enter, and an unsent command is dropped.
- `AppEvent::OpenRow(row)` selects the row, then runs `Action::OpenSelected`. Desktop double-click sends it.
- `AppEvent::SetSort { sort, reverse }` changes the sort and reloads the listing, keeping the selected name. Desktop header clicks send it.
- `AppEvent::SetPreviewEnabled(bool)` switches `config.preview.enabled` for the session.

Folder item counts (T044): when `ExplorerState.child_counts_enabled` is set (the desktop sets it, the TUI does not), a successful
`DirLoaded` also emits `Effect::CountChildren { req, path, dirs, show_hidden }`.
- `CountChildrenHandler` counts each sub-directory's entries through `VirtualFs::read_dir`. It caps the work at 2,000 directories and 100,000 entries per directory, and skips `.`-prefixed names unless hidden files are shown.
- The result comes back as `AppEvent::ChildCountsLoaded`, guarded by `ExplorerState.child_req`, and fills `ExplorerState.child_counts` (keyed by entry name).
- The counts are cleared when the cwd changes. `EffectRuntime` cancels the previous count request.

`ExplorerState.history: NavHistory` keeps the back/forward stacks (100 entries each, no consecutive duplicates).
They change only when a directory load succeeds and moves to another directory:
- A plain navigation pushes the directory just left onto Back and clears Forward.
- `Action::HistoryBack` / `HistoryForward` (`Alt+←` / `Alt+→`, `:back` / `:forward`) record a pending move tied to the load's `ReqId`, so a stale or failed load never moves the history.
- Going back to an ancestor selects the child that was just left, the same way `ParentDir` does.

`clifexp_core::runtime::EffectRuntime` is the `WorkerPool` with the default handlers registered, plus per-kind cancellation of the previous
preview, git-status and open request. Both frontends use it, so `Effect` routing lives in one place.

Keyboard input is UI-agnostic (`clifexp_core::input`, T042). Each frontend maps its native key event to it with a thin adapter:
`crossterm::event::KeyEvent` in `clifexp-tui`, `egui::Event` in `clifexp` (T043).

The desktop adapter (`clifexp::input`) works around how egui delivers keys:
- Printable keys arrive twice in egui, as `Event::Key` and `Event::Text`. Without Ctrl/Alt/Cmd, only `Text` is used (one `Char` per character, as produced). With Ctrl, Alt or Cmd, the `Key` event is mapped to `Char` plus modifiers, and `Text` is ignored.
- AltGr (Ctrl+Alt held together) keeps its `Text`.
- `Event::Copy` / `Cut` map to `Ctrl+c` / `Ctrl+x`, and `Event::Paste` maps to `AppEvent::Paste`.
- Key releases are dropped. OS auto-repeat presses are sent as `Press`, so held keys repeat in the GUI.
- Shift+Tab is `BackTab`, and `Cmd` is `SUPER`.

```rust
pub struct KeyInput { pub code: KeyCode, pub modifiers: KeyModifiers, pub kind: KeyKind }  // KeyInput::new(code, mods) is a Press
pub enum KeyCode { Char(char), Enter, Esc, Tab, BackTab, Backspace, Delete, Insert,
                   Left, Right, Up, Down, Home, End, PageUp, PageDown, F(u8), Unidentified }
pub struct KeyModifiers(u8);       // NONE, SHIFT, CONTROL, ALT, SUPER; |, -, contains, intersects, union
pub enum KeyKind { Press, Repeat, Release }   // update() acts on Press only
```

Rules for adapters: a native key with no `KeyCode` equivalent maps to `KeyCode::Unidentified` (it still reaches `update()`, which
binds nothing to it), and modifiers outside the four above (Hyper, Meta) are dropped. Shift with a `Char` is ignored by the keymap
(`normalize_modifiers`), so adapters pass the produced character as-is (`'G'`, not `Shift+'g'`).

`update(state: &mut AppState, ev: AppEvent) -> Vec<Effect>` is pure with respect to I/O. It is unit-tested
without a terminal. Stale async results are dropped by comparing `ReqId` with the latest request id stored
in the relevant sub-state. This is what keeps fast typing and navigation race-free.

## 4. Terminal Lifecycle (`clifexp-tui` only, NFR-3)

1. `TerminalGuard::enter()` does: enable raw mode, enter the alternate screen, enable bracketed paste,
   hide the cursor, and push keyboard enhancement flags when supported (needed to tell `Ctrl+Tab` apart on Kitty/WezTerm).
2. A panic hook is installed **before** entering. It restores the terminal (the inverse of step 1) and
   then chains to the previous hook, so the panic message prints on a clean screen.
3. `Drop for TerminalGuard` restores the terminal. `main` returns `Result` and never calls `process::exit`
   while the guard is alive.
4. Raw mode turns Ctrl+C into a key event, which maps to "cancel / clear CLI", not quit. SIGTERM/SIGHUP on Unix
   and console close on Windows go through `signal-hook` / `ctrlc` and set `should_quit`, which leads to a normal teardown.
5. Graphics protocol detection (`ratatui_image::picker::Picker::from_query_stdio_with_options`, 200 ms cap) runs after step 1 and
   before the input thread starts, because it reads stdin. Since T045 it runs right after the first frame is drawn, so it does not delay the first frame.
6. Verified behavior (T010, `crates/clifexp-tui/src/terminal.rs` since T042):
   - `enter()` refuses to start when stdout is not a terminal, before any terminal I/O (exit code 1, message on stderr).
   - Raw mode and the alternate screen are required: if either fails, the steps already applied are undone and the error is returned.
     Bracketed paste, cursor hiding and keyboard flags are optional: if one fails (bracketed paste on the legacy Windows console), it is skipped.
   - Restore undoes exactly the applied steps, in reverse. The record is process-wide (`static`), so the panic hook and `Drop` share it and
     the second one does nothing. The panic hook restores only for panics on the thread that entered (the UI owner). Panics on other threads
     go straight to the previous hook and leave the UI running.
   - Panics inside worker jobs never restore the terminal: `WorkerPool` (in `clifexp-core`) flags the job's thread
     (`clifexp_core::event::in_worker_job()`), the TUI panic hook returns early for it, and the pool reports `AppEvent::WorkerError`.
   - The keyboard-protocol query blocks for up to 2 s on a terminal that never answers it (crossterm). Real terminals answer within a few ms.
   - crossterm 0.29 `event::read`/`poll` spin at 100% CPU and ignore their timeout once the tty hangs up (EOF/EIO). So input is never read
     on the main thread, and the input thread is detached on quit, never joined. SIGHUP then ends the main loop normally.
   - ratatui's `Drop for Terminal` `eprintln!`s when it cannot show the cursor, which panics after a hang-up. The binary keeps the ratatui
     `Terminal` in `ManuallyDrop` and leaves the cursor to the guard.
   - `scripts/check-terminal-restore.py` checks all of the above on a pty (Linux/macOS).

## 5. Concurrency & Jobs

- v1.0: a fixed worker pool (`num_cpus.clamp(2, 8)`) that consumes `Effect`s. Long FS commands show a
  spinner in the status line. Cancellation goes through a per-job `Arc<AtomicBool>` checked in walk/copy loops.
  `Ctrl+C` while a job runs cancels it.
- v2.0: a `JobQueue` with ids, progress (bytes/files done of total), the `:jobs` list and `:kill <id>`.
  Commands ending in `&` are enqueued instead of awaited. See plan v2.0.

## 6. File-Operation Journal (prepares FR-2.4 undo)

Every mutating builtin produces `FsOp` records **from v1.0 onward**, even before undo exists:

```rust
pub enum FsOp {
    Create { path: PathBuf, kind: NodeKind },
    Copy { from: PathBuf, to: PathBuf },
    Move { from: PathBuf, to: PathBuf },
    Trash { original: PathBuf, trash_id: TrashItemId },
    DeletePermanent { path: PathBuf },             // not reversible
}
pub struct Transaction { id: u64, command_line: String, ops: Vec<FsOp>, at: SystemTime }
```

v1.0 keeps only an in-memory session journal (shown by `:log`). v1.5 adds `:undo` / `:redo`, which apply the inverse
operations and refuse when the target has changed since (mtime/size check).

## 7. StyledDoc (render model)

```rust
pub struct StyledDoc { pub lines: Vec<SLine>, pub outline: Vec<OutlineItem>, pub pages: Vec<usize>, pub links: Vec<Link>, pub meta: DocMeta }
pub struct SLine { pub spans: Vec<SSpan>, pub source_line: usize }   // source_line: 0-based line of the source text
pub struct SSpan { pub text: String, pub style: SStyle }
pub struct SStyle { pub fg: Option<SColor>, pub bg: Option<SColor>, pub bold: bool, pub italic: bool, pub underline: bool, pub dim: bool, pub code: bool }
pub enum SColor { Ansi(u8), Rgb(u8, u8, u8) }                      // Ansi: 0–15 base, 16–255 xterm palette
pub struct OutlineItem { pub level: u8, pub title: String, pub line: usize }
pub struct Link { pub line: usize, pub start: usize, pub end: usize, pub target: String }
pub struct DocMeta { pub kind: DocKind, pub title: Option<String>, pub wrap_width: usize, pub source_lines: usize }
```

Renderers produce a `StyledDoc` for a given wrap width (0 = no wrap). `StyledDoc::dump()` is the text format for golden tests
(`meta …`, then one `index @source|text` row per line with `[b i u dim code fg=… bg=…]…[/]` around styled spans, then outline, pages
and links). The desktop `DocViewer` (`crates/clifexp/src/ui/doc_viewer.rs`) maps it to `egui::text::LayoutJob`, and `clifexp-tui`
(`src/ui/doc.rs`) maps it to `ratatui::text::Line`. The desktop gives `code` spans without a `bg` a faint background; the TUI keeps
their colors only, and drops all colors under `NO_COLOR`.

Each host (TUI document tab, desktop preview pane, desktop document window) owns a `DocView` (`clifexp-core` `state::DocView`): the
rendered `Arc<StyledDoc>`, `ViewMode` (`Formatted` default, `Source`), first visible display line, latest render width and request id,
search, TOC visibility, loading and error, plus the source bytes of the last render (`source`). `RenderDoc` runs on a worker
(`clifexp-core` `doc::RenderDocHandler`, one cancel token per `DocHost`). It reads the file (20 MB cap) unless the effect carries a
`snapshot`, and returns `RenderedDoc { doc, source, truncated }`; `doc::start_render` is the format dispatch point for T053–T056. A
re-render for a new width reuses the snapshot, so a document window shows the file as it was when opened until `r` (reload) drops it.
`truncated` (the file is over 20 MB) sets `DocView.banner`, which the hosts draw above the document (a TUI tab gives it one row).
Markdown in `Formatted` mode (T054) renders in one pass with `clifexp_render::markdown::render` and sends no patches; `Source` mode
uses the code renderer. The TUI TOC state is `DocView.toc_focus` / `toc_cursor`; `update()` routes keys to it before the keymap while it
is focused, and a tab with the TOC shown renders at `DocView::content_width(width)` (the tab width minus `toc_columns`).

Code and text highlighting streams (T053, `clifexp_render::code::CodeRender`): the worker sends `DocRendered` with every line laid
out (gutter, wrap) and the lines around the anchor already highlighted, then keeps the same job and sends `DocHighlighted` patches of
500 source lines until the file is done or the job is cancelled. Each patch replaces the display lines of its source lines in place
(`Arc::make_mut`), only while its `req` is current. `DocHint` is an `Arc<AtomicUsize>` shared by the `DocView` and its job: every
scroll publishes the top source line, and when it is 500 or more lines past the highlighted part, the next patch is a 200-line window
there, highlighted from a fresh parser state with 200 lines of lookback (approximate until the exact pass arrives). A width change waits `DOC_RESIZE_DEBOUNCE` (100 ms, on the tick) and then re-renders; the result is applied only for the latest
request id, and the first visible line maps to its source line and back, so the anchor line stays on top. `AppState.windows_supported`
(set by the desktop) turns document opens into a document window with the pane's view mode instead of a tab (T074).

Document windows (T074, desktop only): `AppState.windows: DocWindows` (`state/doc_windows.rs`) holds at most `MAX_WINDOWS` (8, shared with image windows)
`DocWindow { id, source, canonical, title, view: DocView, rows, find_open, focus_seq }`, deduplicated by canonical path (opening an
open document bumps `focus_seq`, which the frontend turns into `ViewportCommand::Focus`), plus the focus order and a size hint for
new windows. `state/doc_hosts.rs` routes renders, resizes and scrolling to a `DocHost`. Window key presses arrive as
`DocWindowKey` and resolve in `KeyContext::DocumentWindow`; main-window document commands (`:toc`, `:reload`, `:close` from a window,
later `:page`/`:export txt`) act on the last focused window or report `no document window is open`. The desktop draws each window as
an immediate viewport (`crates/clifexp/src/ui/doc_window.rs`) and translates its keys inside the viewport callback, because eframe's
`raw_input_hook` runs for the root viewport only.

Image windows (T123, desktop only): `AppState.image_windows: ImageWindows` (`state/image_windows.rs`) holds
`ImageWindow { id, viewer: ImageModalState, target, focus_seq }`, deduplicated by the shown image and counted with document windows
against `MAX_WINDOWS`. `state/image_hosts.rs` runs the image viewer logic for an `ImageHost` (`Modal` or `Window(id)`): opening,
gallery moves, zoom, rotation, fullscreen, the per-window decode target, and decode and thumbnail results.
`Effect::DecodeImage` / `DecodeThumbnails` and their events carry the host, and the runtime keeps one cancel token per host, so a
window's decode never cancels the modal's. Opens carry `OpenAs::{Default, Tab, Window}` (and `OpenMode::Window` for `:window`);
`Default` follows `image.open_in`. The desktop draws each window as an immediate viewport (`crates/clifexp/src/ui/image_window.rs`)
with the shared `image_modal::Viewer`.

## 8. Filesystem Access via `VirtualFs` (adr/0015)

```rust
pub trait VirtualFs: Send + Sync {
    fn id(&self) -> BackendId;
    fn capabilities(&self) -> VfsCaps;                         // TRASH | HIDDEN_ATTR | SYMLINKS | PERMS | GIT | SEEK
    fn read_dir(&self, p: &Path) -> io::Result<Box<dyn Iterator<Item = io::Result<VDirEntry>> + Send>>;
    fn metadata(&self, p: &Path) -> io::Result<VMetadata>;
    fn symlink_metadata(&self, p: &Path) -> io::Result<VMetadata>;
    fn open_read(&self, p: &Path) -> io::Result<Box<dyn ReadSeek + Send>>;
    fn create_write(&self, p: &Path, opts: WriteOpts) -> io::Result<Box<dyn Write + Send>>;
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn copy_file(&self, from: &Path, to: &Path, progress: &dyn Fn(u64)) -> io::Result<u64>;
    fn remove_file(&self, p: &Path) -> io::Result<()>;
    fn remove_dir(&self, p: &Path) -> io::Result<()>;
    fn create_dir(&self, p: &Path) -> io::Result<()>;
    fn set_times(&self, p: &Path, atime: Option<SystemTime>, mtime: Option<SystemTime>) -> io::Result<()>;
    fn canonicalize(&self, p: &Path) -> io::Result<PathBuf>;
}
pub struct VPath { pub backend: BackendId, pub path: PathBuf }   // v1.0: BackendId::Local only
```

- v1.0 has one `LocalFs` implementation. A `VfsRegistry` maps `BackendId → Arc<dyn VirtualFs>`. `ExplorerState.cwd` and `ExecContext.cwd` are `VPath`s.
- Rule: builtins, the directory loader, preview/doc loading and archive listing touch files **only** via `VirtualFs`. The local-only
  exceptions (image decode, pdf-extract, git2, archive extraction) take a local `Path`. In v2.5, remote sources are first staged to the temp cache (filesystem-platform.md §10).
- Remote backends (v2.5) live in the crate `clifexp-remote` behind the cargo feature `remote`. They run a contained tokio runtime and bridge to the sync trait with `block_on` on worker threads only (adr/0016).
- Trash, hidden attributes and git are capability-gated (adr/0015).
