# clifexp

[![CI](https://github.com/dragonfly6373/CliFExp/actions/workflows/ci.yml/badge.svg)](https://github.com/dragonfly6373/CliFExp/actions/workflows/ci.yml)

**clifexp** (CLI File Explorer) is a fast, zero-mouse terminal file explorer for Linux, macOS and Windows, written in Rust.

- Linux-style commands (`ls`, `cp`, `mv`, `rm`, `grep`, …) typed into a persistent bottom command bar, executed natively in-process — no shell, no WSL.
- Floating image preview with gallery navigation (Kitty / Sixel / iTerm2 / half-block / ASCII rendering).
- Document tabs for Markdown, HTML, PDF and source code.
- Two frontends on one shared core (`clifexp-core`): the `clifexp` desktop GUI (`eframe`/`egui`, in progress) and the `clifexp-tui` terminal companion (`ratatui`/`crossterm`), a single static binary for SSH and headless servers.

> **Status:** early development — nothing usable yet.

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

Press `:` to type a command or `/` to filter, `Alt+←`/`Alt+→` to go back/forward, and `q` (or close the window) to quit.

### Start the Terminal Companion (`clifexp-tui`)

```bash
# Start in the current directory
cargo run -p clifexp-tui

# Start in a specific directory
cargo run -p clifexp-tui -- /path/to/dir
```

Press `q` to quit.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
