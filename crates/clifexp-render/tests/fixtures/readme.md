# clifexp

[![CI](https://github.com/dragonfly6373/CliFExp/actions/workflows/ci.yml/badge.svg)](https://github.com/dragonfly6373/CliFExp/actions/workflows/ci.yml)

**clifexp** (CLI File Explorer) is a fast, native desktop file explorer for Linux, macOS and Windows, written in pure
Rust (`eframe`/`egui`). It works fully with the mouse or the keyboard, and has a command bar built in.

- Explorer table with file-type icons, folder item counts, Git status badges and the current branch, plus a grid view and
  a resizable preview pane.
- Linux-style commands (`ls`, `cp`, `mv`, `rm`, `grep`, …) typed into a persistent bottom command bar, executed natively
  in-process — no shell, no WSL.
- Floating image preview with gallery navigation.
- Document tabs for Markdown, HTML, PDF and source code.
- Two frontends on one shared core (`clifexp-core`): the `clifexp` desktop GUI and the `clifexp-tui` terminal companion
  (`ratatui`/`crossterm`), a single static binary for SSH and headless servers.

> **Status:** early development. The desktop Explorer and preview pane work. Built-in commands, the image modal and
> document tabs are not implemented yet.

| Feature | Desktop (`clifexp`) | Terminal (`clifexp-tui`) |
|---|---|---|
| Explorer list, live `/` filter, Git badges, branch label | ✅ | ✅ |
| Preview pane (folders, text, image and file metadata) | ✅ resizable | ✅ |
| Folder item counts, grid view, sortable column headers | ✅ | — |
| Tabs, CLI line editor, config loading | ✅ | ✅ |
| Built-in commands (`ls`, `cp`, `mv`, `rm`, …) | planned (Phase 3) | planned (Phase 3) |
| Image modal with gallery | planned (Phase 4) | planned (Phase 4) |
| Document tabs (Markdown, HTML, PDF, code) | planned (Phase 5) | planned (Phase 5) |

## Build, Test & Run

### Build

```bash
# Debug build
cargo build --workspace

# Release builds of the desktop app and the terminal companion
cargo build --release -p clifexp
cargo build --release -p clifexp-tui
```

The desktop app (`clifexp`) uses OpenGL through `eframe`'s glow backend. On Linux it loads the X11 or Wayland and
OpenGL libraries at runtime, so building it needs no extra system packages.

### Run Tests & Checks

```bash
# Run all workspace tests
cargo test --workspace

# Lint and format checks
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check

# Terminal lifecycle & restore verification (Linux/macOS, debug build)
cargo build -p clifexp-tui && python3 -I scripts/check-terminal-restore.py target/debug/clifexp-tui
```

### Start the Desktop App (`clifexp`)

```bash
# Open a window on the current directory
cargo run -p clifexp

# Open a window on a specific directory
cargo run -p clifexp -- /path/to/dir
```

| Input | Action |
|---|---|
| Click / double-click a row | Select (and preview) / open the file or enter the folder |
| `j`/`↓`, `k`/`↑`, `gg`/`Home`, `G`/`End` | Move the cursor |
| `Enter`/`l`/`→` | Open the file or enter the folder |
| `Backspace`/`h`/`←` | Go to the parent folder |
| `Alt+←`/`Alt+→`, mouse back/forward buttons | Back / forward in history |
| `/` | Filter the list (`Esc` clears, `Enter` keeps) |
| `:` | Type a command |
| `.` | Show or hide hidden files |
| `r`/`F5`, `~` | Reload, go home |
| Column header click | Sort by that column (click again to reverse) |
| Toolbar buttons | List / grid view, show or hide the preview pane |
| `Ctrl`+`+`/`=`, `Ctrl`+`-`, `Ctrl`+`0` (`Cmd` on macOS) | Zoom the interface in, out, or reset (also in the ☰ menu) |
| `q` or close the window | Quit |

The app follows the OS display scale (Windows and macOS display settings; `Xft.dpi` or the Wayland output scale on
Linux), and the zoom keys scale on top of that. To force a scale on X11, set `WINIT_X11_SCALE_FACTOR`, for example
`WINIT_X11_SCALE_FACTOR=1.5 cargo run -p clifexp`.

Drag the preview pane's left edge to resize it. On narrow windows the `Type` column and then the preview pane are
hidden automatically.

### Start the Terminal Companion (`clifexp-tui`)

```bash
# Start in the current directory
cargo run -p clifexp-tui

# Start in a specific directory
cargo run -p clifexp-tui -- /path/to/dir
```

It uses the same Explorer keys as the desktop app. Press `q` to quit.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
