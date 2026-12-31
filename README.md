# clifexp

[![CI](https://github.com/dragonfly6373/CliFExp/actions/workflows/ci.yml/badge.svg)](https://github.com/dragonfly6373/CliFExp/actions/workflows/ci.yml)

**clifexp** (CLI File Explorer) is a fast file explorer written in pure Rust. Version 1.1 is released for **Linux only**;
macOS and Windows come in a later release. It works fully
with the mouse or the keyboard and has a command bar built in: `ls`, `cp`, `mv`, `rm`, `grep` and more run in-process,
with no shell and no WSL.

It comes as two programs on one shared core:

- **`clifexp`**, the desktop app (`eframe`/`egui`): an Explorer list or grid with Git badges, a preview pane, a sidebar with
  Search Home and bookmarks, a file menu (Open With…, Cut, Copy, Paste, Move to Trash, Set as Background), image windows
  and a gallery, and document windows for Markdown, HTML, PDF (real pages, printing) and source code.
- **`clifexp-tui`**, the terminal companion (`ratatui`/`crossterm`): the same Explorer, command line, image modal and document
  tabs in a terminal, with PDF pages drawn through the terminal's image protocol. On Linux it is a single static binary for SSH sessions and headless servers.

![The desktop Explorer](project-info/ui-design/png/1_explorer.png)

| | |
|---|---|
| ![Image window](project-info/ui-design/png/8_image_window.png) | ![Document window](project-info/ui-design/png/6_document_window.png) |

## Install

### Release archives

Download the archive for your system from the [GitHub Releases](https://github.com/dragonfly6373/CliFExp/releases) page and
check it against `SHA256SUMS` (`sha256sum -c SHA256SUMS --ignore-missing`).

| System | Archive | Contains |
|---|---|---|
| Linux x86_64 / ARM64, desktop | `clifexp-<version>-{x86_64,aarch64}-unknown-linux-gnu.tar.gz` | `clifexp` |
| Linux x86_64 / ARM64, terminal and servers | `clifexp-tui-<version>-{x86_64,aarch64}-unknown-linux-musl.tar.gz` | `clifexp-tui` (static) |

Unpack the archive and put the binaries on your `PATH`. Every archive includes this README, both license files and
`THIRD-PARTY-NOTICES.md`. The desktop app loads X11 or Wayland and OpenGL at run time; no other package is needed.

macOS and Windows have no release archives in v1.1. The code builds and its tests run on both in CI, but the apps have not
been checked there; building from source on them is at your own risk. The desktop features that talk to the operating system
(file clipboard shared with other apps, Open With…, Set as Background, PDF printing) are implemented for Linux only.

### With Cargo

```bash
cargo install clifexp        # the desktop app
cargo install clifexp-tui    # the terminal companion
```

Building needs Rust 1.100 or newer and a C compiler (libgit2 and zlib are built from source).

## Quick start

```bash
clifexp ~/Projects           # open a window on a folder (default: the current folder)
clifexp-tui /var/log         # the same in the terminal
```

| Keys | Action |
|---|---|
| `j` `k` / arrows, `gg` `G` | Move the cursor, first / last entry |
| `Enter` `l`, `Backspace` `h` | Open the file or folder, go to the parent folder |
| `/` | Filter the list as you type (`Esc` clears) |
| `:` | Type a command, for example `:cp notes.md backup/` or `:grep -rn TODO src` |
| `.` `~` `F5` | Show hidden files, go home, reload |
| `?` | Help: every key and command (`:help cp` jumps to one) |
| `q` | Close the tab, modal or window; quit from the Explorer |

On the desktop the mouse does everything too: double-click opens, right-click shows a menu, the ☰ menu has Preferences
(`Ctrl+,`), Keyboard Shortcuts (`Ctrl+?`) and the theme (System, Dark, Light).

The full lists, generated from the in-app help:

### Desktop features (v1.1)

| Keys | Action |
|---|---|
| `Ctrl+Shift+F` | Search Home: type a name and press `Enter`. The matches under your home folder stream into the output panel as links (at most 1,000; hidden folders, `.git` and `node_modules` are skipped unless hidden files are shown); `Ctrl+C` stops the search |
| `Ctrl+X` `Ctrl+C` `Ctrl+V` | Cut, copy and paste files in the Explorer. They go through the system clipboard, so other file managers can paste what you copied and the reverse. `Ctrl+C` copies only while the file list has focus and no command is running; otherwise it cancels the job |
| `Delete` | Move the focused entry to the trash (`:trash`) |
| `Ctrl+P` | Print the PDF in the focused document window or Explorer row |
| `Alt+Enter` | Properties |

- **Sidebar:** the strip is `☰  clifexp  🔍`; 🔍 opens Search Home. The Bookmarks section sits between Places and Devices and
  is read from `bookmarks.toml` in the data folder (`~/.local/share/clifexp/` on Linux). Click to go there; a missing folder is dimmed
  with a `?`; right-click for Rename and Remove. **Add to Bookmarks** is in the Folder menu and in the right-click menu of a
  folder. The `:bookmark` and `:jump` commands are not in v1.1.
- **Entry menu (right-click):** Open, Open in New Window (images), Open With… (the system's app chooser), Cut, Copy,
  Move to Trash, Set as Background (images), Print… (PDF), Add to Bookmarks (folders) and Properties. Paste is in the Folder menu. Items the system
  cannot provide are disabled with the reason.
- **PDF Page view:** a PDF opens as real pages in a continuous scroll (images, drawings and layout included). `v` switches between
  Page and Text. `]` `[` change page, `+` `-` zoom, `0` cycles Fit Width and Fit Page, `R` rotates, `t` opens the outline (or page
  thumbnails), `/` searches the text. The preview pane shows the first page. In `clifexp-tui` a PDF opens in Text view and
  `v` switches to Page view, one page at a time, drawn through the terminal's image protocol (half blocks or ASCII
  elsewhere).
- **Printing:** `Ctrl+P` or `:print` sends the original PDF. On Linux it uses the desktop's print dialog (the XDG print portal);
  when no portal answers, a small dialog prints through CUPS. `clifexp-tui` has `:print` too: it asks for confirmation and
  names the printer, because the printer belongs to the machine that runs the program. Each job is sent once.

- [Desktop reference](docs/reference-desktop.md): every key, `:` command and shell command of `clifexp`.
- [Terminal reference](docs/reference-terminal.md): the same for `clifexp-tui`.
- [Configuration reference](docs/configuration.md): every `config.toml` key with its default.

## The command line is not a shell

Commands run inside clifexp on its own file layer, the same way on every system. Some things a shell would do are not
supported:

- **No pipes or redirections.** `|`, `>`, `>>`, `<` and `<<` are refused with an error that names the operator.
- **One command per line.** `&&` and `;` are refused with "chaining is available in v1.5", and a trailing `&` with
  "background jobs are available in v2.0".
- **No external programs.** Only the built-in commands run (`cd`, `pwd`, `ls`, `cp`, `mv`, `rm`, `mkdir`, `touch`, `echo`,
  `grep`, `find`, `du`, `dd`, `tar`, `zip`, `unzip`; options in the reference). `~` expands to your home folder; `~user` does not.

## Deleting files

> [!WARNING]
> **`rm -f` deletes permanently, at once, with no confirmation, and it cannot be undone.** The same goes for `rm -rf`.

- **`rm <path>` moves the file to the OS trash** (Recycle Bin, Trash), where you can restore it.
- **When there is no trash** (some network and removable drives), `[general] trash_fallback` decides:
  `prompt` (default) asks `Trash unavailable on this filesystem. Permanently delete <file>? [y/N]` and keeps the file unless
  you answer `y`; `permanent` deletes with a warning; `error` deletes nothing and reports the error.
- **`Delete`** (and Move to Trash in the menu, `:trash`) always uses the trash, as `rm --trash` does.
- `rm --permanent` (or `delete_mode = "permanent"`) deletes permanently but still asks before a recursive delete.
  `rm --trash` always uses the trash, even together with `-f`.
- Deleting `/`, your home folder, a drive root, or the current folder or one that contains it is refused, also with `-f`,
  unless you add `--no-preserve-root`.

## Configuration

clifexp reads `config.toml` from the config folder: `~/.config/clifexp/` on Linux, `~/Library/Application Support/clifexp/`
on macOS and `%APPDATA%\clifexp\` on Windows. `--config <file>` or `$CLIFEXP_CONFIG` picks another file, and
`--print-default-config` prints every key with its default. Most settings can also be changed in Preferences (`:settings`),
which saves them to that file. The [configuration reference](docs/configuration.md) lists every key.

## Known limitations

- **Image above the GPU texture limit:** an image larger than the graphics card's texture limit (often 2048 or 4096 px, up to 8192 px
  after zoom) can crash the desktop app (`crates/clifexp/src/ui/image_modal.rs`, `upload`; image windows share it). Not fixed in v1.1 (task T135).
- **PDF:** pages are drawn by `hayro`, a young pure-Rust renderer: a page it cannot draw shows a placeholder and Text view may
  still work. Search finds text but does not highlight it on the page, and there is no OCR: a scanned page has no text in
  Text view or search. A PDF encrypted with a password does not open. Text view reflows lines and may start a new paragraph where a wrapped line continues with a capital letter.
- **Printing:** Linux only, through the print portal or CUPS. A remote CUPS server must be reached over plain TCP; `ipps://`,
  `https://`, port 443 and `CUPS_ENCRYPTION=Required` are refused rather than sent unencrypted.
- **Wayland:** the file clipboard is checked on X11. Native Wayland file-list clipboard is not implemented yet.
- **Images in terminals:** Kitty, WezTerm and iTerm2 show real images; Windows Terminal 1.22+ and some others use sixel;
  everything else gets half-block characters. **Inside tmux** images always use half blocks. The legacy Windows console
  (conhost) with a raster font or a non-UTF-8 code page uses plain ASCII; `chcp 65001` with a TrueType font gives half
  blocks. `CLIFEXP_IMAGE_PROTOCOL` or `[image] protocol` overrides the choice.
- **Coming in v1.5:** undo and redo, multi-selection with `$SEL`, command chaining, the `:bookmark` and `:jump` commands, `:yank`, image pan,
  archive peek and the table viewer for CSV, JSON and Parquet (v1.1 shows those files as text). Remote folders (SFTP, S3)
  come in v2.5.
- **Tested on:** Linux X11 (desktop, including scaling under Xvfb; clipboard, Open With… and Set as Background on XFCE with the
  portal) and terminals driven through tmux. Wayland, KDE, fractional scaling, mixed-DPI monitors and other terminal emulators were not
  checked for v1.1. macOS and Windows are not supported yet.
- Everything under `project-info/` is the project's planning and design record, not user documentation.

## Build from source

```bash
cargo build --release -p clifexp        # target/release/clifexp
cargo build --release -p clifexp-tui    # target/release/clifexp-tui
```

The static Linux `clifexp-tui` is built with `cargo zigbuild --release -p clifexp-tui --target x86_64-unknown-linux-musl`
(zig 0.15.2); `.github/workflows/release.yml` builds every release archive.

Checks run before every change:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --all-features --locked
scripts/check-dep-direction.sh
cargo build -p clifexp-tui && python3 -I scripts/check-terminal-restore.py target/debug/clifexp-tui
cargo deny --locked check licenses bans sources
```

`docs/reference-*.md` and `docs/configuration.md` are generated: after changing a key, command or config default, run
`CLIFEXP_UPDATE_DOCS=1 cargo test -p clifexp-core reference_docs`. `THIRD-PARTY-NOTICES.md` is generated by
`python3 -I scripts/third-party-notices.py`.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. This is the `license = "MIT OR Apache-2.0"` of every crate in the workspace.

The binaries include third-party code under other permissive licenses, listed with their texts in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md). Among them: libgit2 (GPL-2.0 with the linking exception, which allows
distributing it inside other programs), zlib, the Boost-licensed `clipboard-win` and `error-code` (Windows), the Material Symbols icon font (Apache-2.0), and the fonts
bundled by egui (SIL Open Font License, Ubuntu Font Licence).

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as
defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
