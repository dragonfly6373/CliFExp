# [T010] Terminal lifecycle guard, panic hook and signal handling

## Metadata
- **Owner:** nguyen.dang@evolus.vn and Claude Code (Opus 5.5)
- **Branch:** task/T010-terminal-lifecycle
- **Parent Plan:** [.project-info/plans/v1.0-mvp.md] (Phase 1: Foundation)
- **Canonical KB Docs:** EvolusKB: none applicable (no Rust/TUI coverage, searched 2026-12-18). Upstream: docs.rs/ratatui (init/restore), docs.rs/crossterm, docs.rs/signal-hook, docs.rs/ctrlc
- **Scripts:** scripts/check-terminal-restore.py (pty restore check, written by this task)
- **Local Specs & ADRs:** .project-info/specs/architecture.md, .project-info/specs/quality-and-nfr.md; .project-info/adr/0001-rust-ratatui-crossterm-stack.md
- **Depends on:** T002
- **Status:** Completed (approved by user 2026-12-18)

## Objective
Implement `TerminalGuard` per architecture.md §4: raw mode, alt screen, bracketed paste, hidden cursor and keyboard enhancement
flags (when supported). Add a chained panic hook and Drop-based restore, and route SIGTERM/SIGHUP/console-close to a graceful quit flag (NFR-3).

## Acceptance Criteria
- [x] After a normal quit, the panic path (`CLIFEXP_TEST_PANIC=1`) and SIGTERM, the shell prompt works normally: echo on, cursor visible, main screen
- [x] The panic message is printed after restore, so it is readable
- [x] Keyboard enhancement flags are pushed only if `supports_keyboard_enhancement()` is true, and are popped on restore
- [x] Unit-testable pieces (the restore sequence builder) have tests. A manual check on Linux is recorded in notes, with macOS/Windows deferred to T062

## Implementation Steps
- [x] Implement the guard in `clifexp/src/terminal.rs`
- [x] (from T002) Remove the `use crossterm as _;` / `use ratatui as _;` placeholders in `clifexp/src/main.rs` once these crates are used
- [x] Install the panic hook before entering; chain the previous hook
- [x] Add the signal handling thread that sends `AppEvent::Quit`-equivalent
- [x] Add the `CLIFEXP_TEST_PANIC` hook (debug and test builds plus the env var)
- [x] Manual verification and notes

## Session Notes & Progress Ledger
### 2026-12-18 (Session 1)
- **Setup:** user approved T005 (retired in `53a5abd` on the T005 branch). Branch `task/T010-terminal-lifecycle` from it.
- **Changes:**
  - `crates/clifexp/src/terminal.rs`: `Step` (RawMode, AlternateScreen, BracketedPaste, HideCursor, KeyboardEnhancement), the `TermOps` trait,
    `enter_with`/`restore_with` (the "restore sequence builder": undoes exactly the applied steps in reverse, every step attempted, first
    error returned, idempotent), `Crossterm` (real ops), `TerminalGuard` (process-wide record + owner `ThreadId`, `!Send`, restore on Drop),
    `install_panic_hook` (restore then chain; owner thread only; `try_lock` with a restore-everything fallback), `spawn_quit_listener`
    (Unix: signal-hook `Signals` for SIGTERM/SIGHUP/SIGINT on a `quit-signals` thread; Windows: `ctrlc` with `termination`).
    Keyboard flags: `DISAMBIGUATE_ESCAPE_CODES` only, pushed only if `supports_keyboard_enhancement()`.
  - `crates/clifexp/src/main.rs`: `main` → `run()` → `ExitCode` (no `process::exit`; the error is written with `writeln!` and the result ignored, because `eprintln!` panics on a dead tty). Panic hook → quit listener (sets an `AtomicBool`) →
    guard → `placeholder_loop` (centered version/start-dir/"press q to quit" frame; `q` quits, resize redraws; replaced by T011/T013).
    `CLIFEXP_TEST_PANIC=1` panics after the first frame, debug builds only (`cfg!(debug_assertions)`). Removed the `crossterm`/`ratatui`
    placeholder `use … as _` lines (engine/platform/render ones stay until those crates are used).
  - `crates/clifexp/tests/cli.rs`: `refuses_to_start_without_a_terminal` (stdout captured → exit 1, empty stdout, exact stderr message).
  - Deps: `signal-hook = "0.3.18"` (cfg(unix); already in the graph via crossterm, so no duplicate; 0.4.6 exists) and
    `ctrlc = { version = "3.5.4", features = ["termination"] }` (cfg(windows); pulls windows-sys 0.61.2, already present).
  - `scripts/check-terminal-restore.py`; specs/architecture.md §4 item 6; specs/quality-and-nfr.md §2 (panic flag is debug-only);
    backlog T011 "Constraints from T010".
- **Verified:**
  - `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`,
    `cargo test --workspace --all-features --locked` (21 passed: 8 new terminal unit tests + 1 new integration test), `cargo deny check`
    (ok; still the 2 pre-existing duplicate warnings, windows-sys 0.61/0.101 and windows-link), `scripts/check-dep-direction.sh` ok.
  - Windows: `cargo xwin clippy -p clifexp --all-targets --target x86_64-pc-windows-msvc -- -D warnings` clean (type-checks the `ctrlc` path).
    Not run on Windows.
  - Linux manual check, automated: `python3 -I scripts/check-terminal-restore.py target/debug/clifexp` → ALL PASS. On a pty with a controlling
    tty, for both a kitty-protocol terminal and a non-kitty one: `q`, `CLIFEXP_TEST_PANIC=1` (exit 101) and SIGTERM; plus SIGHUP and SIGINT via
    kill, the Ctrl+C key (does not quit, then `q`), resize then `q`, and closing the pty master (real hang-up, exit 0). Each run checks: termios
    identical to before launch (echo and icanon on), `CSI > 1 u` pushed only with support and `CSI < u` popped only if pushed, cursor shown,
    bracketed paste off, alternate screen left, restore order keyboard → cursor → paste → alt screen, and for the panic the message printed
    after leaving the alternate screen (raw bytes show `\r\n` line endings, so cooked output processing was back). First frame in 4–14 ms.
- **Findings:**
  - crossterm 0.29.0 (latest) `event::read`/`poll` spin at 100% CPU and ignore the timeout after a tty hang-up: the inner read loop only
    breaks on `WouldBlock`, so EOF (`Ok(0)`) and EIO loop forever. The first version polled on the main thread and hung on hang-up. Fixed by
    reading input on a detached thread (as architecture §2 already intends). Recorded in architecture §4.6 and as a T011 constraint.
  - ratatui 0.30 `Drop for Terminal` `eprintln!`s "Failed to show the cursor" on a dead tty, and `eprintln!` panics → exit 101 after a hang-up.
    Fixed with `ManuallyDrop` on the ratatui `Terminal`; the guard restores the cursor anyway.
  - Bracketed paste returns `Unsupported` on the legacy Windows console API, so it is an optional step. Raw mode and alt screen are required.
  - `supports_keyboard_enhancement()` blocks up to 2 s if the terminal never answers the DA query (Windows: always false, no query).
  - Windows console close: Windows ends the process shortly after the handler returns, so a full teardown is not guaranteed there (the console is
    gone anyway). To check on a real machine in T062.
  - Deviation: SIGINT is handled like SIGTERM (only reachable via `kill -INT` or before raw mode). The spec named SIGTERM/SIGHUP only.
  - Deviation: the binary refuses to start when stdout is not a terminal (exit 1). This also makes the no-tty path testable in CI without
    touching the developer's terminal.
- **KB Consulted:** none (no EvolusKB Rust coverage). Sources in `~/.cargo/registry`: crossterm 0.29.0 (`event.rs`, `event/read.rs`,
  `event/source/unix/mio.rs`, `terminal/sys/{unix,windows}.rs`), ratatui 0.30.2 (`lib.rs`, `init.rs`); `cargo info` for signal-hook/ctrlc.
- **Not done:** macOS/Windows runtime checks (deferred to T062 per the acceptance criteria). CI is still deferred (T003).
- **Review (2026-12-18):** the user approved all three decisions: SIGINT handled like SIGTERM/SIGHUP; the stdout TTY gate (exit 1,
  message on stderr); `CLIFEXP_TEST_PANIC` limited to debug builds, so T062 uses a debug build for the panic step.
- **Next:** user reviews T010. After approval: retire it, tick T010 in plans/v1.0-mvp.md, then T012 (T011 depends on T010 and T012).
