# clifexp

[![CI](https://github.com/dragonfly6373/CliFExp/actions/workflows/ci.yml/badge.svg)](https://github.com/dragonfly6373/CliFExp/actions/workflows/ci.yml)

**clifexp** (CLI File Explorer) is a fast file explorer for Linux, macOS and Windows, written in pure Rust. It works fully
with the mouse or the keyboard and has a command bar built in: `ls`, `cp`, `mv`, `rm`, `grep` and more run in-process,
with no shell and no WSL.

It comes as two programs on one shared core:

- **`clifexp`**, the desktop app (`eframe`/`egui`): an Explorer list or grid with Git badges, a preview pane, image windows
  and a gallery, and document windows for Markdown, HTML, PDF and source code.
- **`clifexp-tui`**, the terminal companion (`ratatui`/`crossterm`): the same Explorer, command line, image modal and document
  tabs in a terminal. On Linux it is a single static binary for SSH sessions and headless servers.

![The desktop Explorer](project-info/ui-design/png/1_explorer.png)

| | |
|---|---|
| ![Image window](project-info/ui-design/png/8_image_window.png) | ![Document window](project-info/ui-design/png/6_document_window.png) |

## Install

### Release archives

Download the archive for your system from the [GitHub Releases](https://github.com/dragonfly6373/CliFExp/releases) page and
check it against `SHA256SUMS` (`sha256sum -c SHA256SUMS --ignore-missing` on Linux, `shasum -a 256 -c` on macOS,
`Get-FileHash` in PowerShell).

| System | Archive | Contains |
|---|---|---|
| Linux x86_64 / ARM64, desktop | `clifexp-<version>-{x86_64,aarch64}-unknown-linux-gnu.tar.gz` | `clifexp` |
| Linux x86_64 / ARM64, terminal and servers | `clifexp-tui-<version>-{x86_64,aarch64}-unknown-linux-musl.tar.gz` | `clifexp-tui` (static) |
| macOS Intel / Apple silicon | `clifexp-<version>-{x86_64,aarch64}-apple-darwin.tar.gz` | `clifexp`, `clifexp-tui` |
| Windows x64 / ARM64 | `clifexp-<version>-{x86_64,aarch64}-pc-windows-msvc.zip` | `clifexp.exe`, `clifexp-tui.exe` |

Unpack the archive and put the binaries on your `PATH`. Every archive includes this README, both license files and
`THIRD-PARTY-NOTICES.md`. On Linux the desktop app loads X11 or Wayland and OpenGL at run time; no other package is needed.
The macOS binaries are not notarized: the first start may need **Open** from the Finder context menu.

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

- **PDF:** text only. Images and vector drawings are not shown, a scanned page without a text layer shows "(no text on this page)" (no
  OCR), and the reflow starts a new paragraph when a wrapped line continues with a capital letter. A PDF
  encrypted with a password does not open.
- **Images in terminals:** Kitty, WezTerm and iTerm2 show real images; Windows Terminal 1.22+ and some others use sixel;
  everything else gets half-block characters. **Inside tmux** images always use half blocks. The legacy Windows console
  (conhost) with a raster font or a non-UTF-8 code page uses plain ASCII; `chcp 65001` with a TrueType font gives half
  blocks. `CLIFEXP_IMAGE_PROTOCOL` or `[image] protocol` overrides the choice.
- **Coming in v1.5:** undo and redo, multi-selection with `$SEL`, command chaining, bookmarks, `:yank`, image pan,
  archive peek and the table viewer for CSV, JSON and Parquet (v1.0 shows those files as text). Remote folders (SFTP, S3)
  come in v2.5.
- **Desktop scaling** was checked on X11 and Xvfb. Wayland fractional scaling, mixed-DPI monitors, macOS and Windows are
  covered by the release smoke checks.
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
