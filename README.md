# clifexp

[![CI](https://github.com/dragonfly6373/CliFExp/actions/workflows/ci.yml/badge.svg)](https://github.com/dragonfly6373/CliFExp/actions/workflows/ci.yml)

**clifexp** (CLI File Explorer) is a fast, zero-mouse terminal file explorer for Linux, macOS and Windows, written in Rust.

- Linux-style commands (`ls`, `cp`, `mv`, `rm`, `grep`, …) typed into a persistent bottom command bar, executed natively in-process — no shell, no WSL.
- Floating image preview with gallery navigation (Kitty / Sixel / iTerm2 / half-block / ASCII rendering).
- Document tabs for Markdown, HTML, PDF and source code.
- Single static binary.

> **Status:** early development — nothing usable yet.

## Build, Test & Run

### Build

```bash
# Debug build
cargo build --workspace

# Release build
cargo build --release -p clifexp
```

### Run Tests & Checks

```bash
# Run all workspace tests
cargo test --workspace

# Lint and format checks
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check

# Terminal lifecycle & restore verification (Linux/macOS, debug build)
cargo build -p clifexp && python3 -I scripts/check-terminal-restore.py target/debug/clifexp
```

### Start the App

```bash
# Start in the current directory
cargo run -p clifexp

# Start in a specific directory
cargo run -p clifexp -- /path/to/dir
```

Press `q` to quit.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
