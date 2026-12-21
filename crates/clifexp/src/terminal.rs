//! Terminal lifecycle (NFR-3): `TerminalGuard`, the restoring panic hook and quit signals.
//!
//! Spec: architecture.md §4.
//!
//! - [`TerminalGuard::enter`] applies the [`Step`]s in order and records the ones that succeeded.
//! - The terminal is restored by undoing exactly the recorded steps, in reverse order. This runs on `Drop`
//!   and from the panic hook installed by [`install_panic_hook`]. Whichever runs first takes the record,
//!   so the second run does nothing.
//! - [`spawn_quit_listener`] turns SIGTERM/SIGHUP/SIGINT (Unix) or console close/logoff/shutdown (Windows)
//!   into a callback. The caller sets its quit flag there, so the normal teardown path runs.
//!
//! The step logic is generic over [`TermOps`], so it is unit-tested with a fake backend and no terminal.

use std::cell::Cell;
use std::io::{self, IsTerminal as _, Write as _};
use std::marker::PhantomData;
use std::panic;
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread::{self, ThreadId};

use crossterm::event::{
    DisableBracketedPaste, EnableBracketedPaste, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use crossterm::{cursor, execute, terminal};

/// One reversible terminal mode change made by [`TerminalGuard::enter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    RawMode,
    AlternateScreen,
    BracketedPaste,
    HideCursor,
    /// Kitty keyboard protocol flags, pushed only when the terminal reports support (adr/0001).
    KeyboardEnhancement,
}

impl Step {
    /// The order in which the steps are applied. Restoring undoes the applied ones in reverse.
    pub const ENTER_ORDER: [Self; 5] = [
        Self::RawMode,
        Self::AlternateScreen,
        Self::BracketedPaste,
        Self::HideCursor,
        Self::KeyboardEnhancement,
    ];

    /// Whether the UI cannot work without this step. If an optional step fails (for example bracketed
    /// paste on the legacy Windows console), it is skipped and never undone.
    pub fn is_required(self) -> bool {
        matches!(self, Self::RawMode | Self::AlternateScreen)
    }
}

/// The terminal operations the lifecycle needs. [`Crossterm`] is the real implementation.
pub trait TermOps {
    fn apply(&mut self, step: Step) -> io::Result<()>;
    fn undo(&mut self, step: Step) -> io::Result<()>;
    fn supports_keyboard_enhancement(&mut self) -> bool;
}

/// Applies [`Step::ENTER_ORDER`] and returns the steps that took effect, in order.
///
/// If a required step fails, the steps applied so far are undone and the error is returned.
pub fn enter_with(ops: &mut impl TermOps) -> io::Result<Vec<Step>> {
    let mut applied = Vec::with_capacity(Step::ENTER_ORDER.len());
    for step in Step::ENTER_ORDER {
        if step == Step::KeyboardEnhancement && !ops.supports_keyboard_enhancement() {
            continue;
        }
        match ops.apply(step) {
            Ok(()) => applied.push(step),
            Err(err) if step.is_required() => {
                // The original error matters more than a failure while rolling back.
                let _ = restore_with(ops, &mut applied);
                return Err(err);
            }
            Err(_) => {}
        }
    }
    Ok(applied)
}

/// Undoes `applied` in reverse order and leaves it empty, so a second call does nothing.
///
/// Every step is attempted even if an earlier one fails (a broken terminal should still get its cursor
/// back). The first error is returned.
pub fn restore_with(ops: &mut impl TermOps, applied: &mut Vec<Step>) -> io::Result<()> {
    let mut first_err = None;
    while let Some(step) = applied.pop() {
        if let Err(err) = ops.undo(step) {
            first_err.get_or_insert(err);
        }
    }
    first_err.map_or(Ok(()), Err)
}

/// The real terminal, through crossterm. Escape sequences go to stdout, where ratatui draws.
pub struct Crossterm;

impl Crossterm {
    /// Enough to tell `Ctrl+Tab` and `Ctrl+Shift+Tab` apart (adr/0001). Key release events and
    /// "all keys as escape codes" are left off because they would change how text input arrives.
    const KEYBOARD_FLAGS: KeyboardEnhancementFlags = KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES;
}

impl TermOps for Crossterm {
    fn apply(&mut self, step: Step) -> io::Result<()> {
        let mut out = io::stdout();
        match step {
            Step::RawMode => terminal::enable_raw_mode(),
            Step::AlternateScreen => execute!(out, terminal::EnterAlternateScreen),
            Step::BracketedPaste => execute!(out, EnableBracketedPaste),
            Step::HideCursor => execute!(out, cursor::Hide),
            Step::KeyboardEnhancement => {
                execute!(out, PushKeyboardEnhancementFlags(Self::KEYBOARD_FLAGS))
            }
        }
    }

    fn undo(&mut self, step: Step) -> io::Result<()> {
        let mut out = io::stdout();
        match step {
            Step::RawMode => terminal::disable_raw_mode(),
            Step::AlternateScreen => execute!(out, terminal::LeaveAlternateScreen),
            Step::BracketedPaste => execute!(out, DisableBracketedPaste),
            Step::HideCursor => execute!(out, cursor::Show),
            Step::KeyboardEnhancement => execute!(out, PopKeyboardEnhancementFlags),
        }
    }

    fn supports_keyboard_enhancement(&mut self) -> bool {
        // Unix: a query answered by the terminal (up to 2 s if it never answers). Windows: always false.
        terminal::supports_keyboard_enhancement().unwrap_or(false)
    }
}

/// The steps currently applied to the real terminal and the thread that applied them.
struct Active {
    applied: Vec<Step>,
    owner: ThreadId,
}

/// Process-wide because the terminal is process-wide, and because the panic hook cannot reach the guard.
static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

fn lock_active() -> MutexGuard<'static, Option<Active>> {
    ACTIVE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Owns the terminal's UI modes for as long as it is alive. Dropping it restores the terminal.
///
/// Not `Send`: the thread that enters is the UI owner (architecture.md §2), and the panic hook only
/// restores the terminal for panics on that thread.
#[must_use = "dropping the guard immediately restores the terminal"]
pub struct TerminalGuard {
    _not_send: PhantomData<*const ()>,
}

impl TerminalGuard {
    /// Switches the terminal into UI mode (architecture.md §4 step 1).
    ///
    /// Fails if stdout is not a terminal, if a required step fails (nothing is left changed), or if a
    /// guard is already alive.
    pub fn enter() -> io::Result<Self> {
        if !io::stdout().is_terminal() {
            return Err(io::Error::other("stdout is not a terminal"));
        }
        let mut active = lock_active();
        if active.is_some() {
            return Err(io::Error::other("the terminal is already in UI mode"));
        }
        let applied = enter_with(&mut Crossterm)?;
        *active = Some(Active {
            applied,
            owner: thread::current().id(),
        });
        Ok(Self {
            _not_send: PhantomData,
        })
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        // Already empty if the panic hook restored first. Take the record out so no I/O runs under the lock.
        let taken = lock_active().take();
        if let Some(mut active) = taken {
            // Nothing useful can be done with an error while dropping.
            let _ = restore_with(&mut Crossterm, &mut active.applied);
        }
    }
}

thread_local! {
    static IN_WORKER_JOB: Cell<bool> = const { Cell::new(false) };
}

pub fn with_worker_panic_guard<R>(f: impl FnOnce() -> R) -> R {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            IN_WORKER_JOB.with(|flag| flag.set(false));
        }
    }
    IN_WORKER_JOB.with(|flag| flag.set(true));
    let _reset = Reset;
    f()
}

/// Installs a panic hook that restores the terminal and then calls the previous hook, so the panic
/// message prints on the normal screen with echo on (architecture.md §4 step 2).
///
/// Call it once, before [`TerminalGuard::enter`]. Panics on other threads go straight to the previous
/// hook and leave the UI running; the worker pool (T011) reports them as error events.
pub fn install_panic_hook() {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        if IN_WORKER_JOB.with(Cell::get) {
            return;
        }
        restore_after_panic();
        previous(info);
    }));
}

fn restore_after_panic() {
    let me = thread::current().id();
    let mut taken = match ACTIVE.try_lock() {
        Ok(mut active) => take_if_owner(&mut active, me),
        Err(TryLockError::Poisoned(poisoned)) => take_if_owner(&mut poisoned.into_inner(), me),
        // Only possible if the panic happened inside `enter()`, on the owner thread, while the lock was
        // held. The record is unknown, so undo every step. Undoing a step that was never applied is
        // harmless: it resets a mode to its default or is rejected and ignored.
        Err(TryLockError::WouldBlock) => Some(Step::ENTER_ORDER.to_vec()),
    };
    if let Some(applied) = taken.as_mut() {
        let _ = restore_with(&mut Crossterm, applied);
        // Make sure the restore sequences are out before the previous hook writes the message to stderr.
        let _ = io::stdout().flush();
    }
}

fn take_if_owner(active: &mut Option<Active>, me: ThreadId) -> Option<Vec<Step>> {
    if active.as_ref().is_some_and(|a| a.owner == me) {
        active.take().map(|a| a.applied)
    } else {
        None
    }
}

/// Calls `on_quit` from a background thread each time the process is asked to terminate
/// (architecture.md §4 step 4).
///
/// - Unix: SIGTERM, SIGHUP and SIGINT. In raw mode, Ctrl+C is a key event, so SIGINT only comes from
///   outside (`kill -INT`) or arrives before the guard is entered.
/// - Windows: console close, logoff and shutdown, plus Ctrl+C/Ctrl+Break outside raw mode. Windows ends
///   the process soon after a close event, so a full teardown is not guaranteed there.
pub fn spawn_quit_listener(on_quit: impl Fn() + Send + 'static) -> io::Result<()> {
    #[cfg(unix)]
    {
        use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
        use signal_hook::iterator::Signals;

        let mut signals = Signals::new([SIGTERM, SIGHUP, SIGINT])?;
        thread::Builder::new()
            .name("quit-signals".into())
            .spawn(move || {
                for _ in signals.forever() {
                    on_quit();
                }
            })?;
        Ok(())
    }
    #[cfg(windows)]
    {
        ctrlc::set_handler(on_quit).map_err(io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records every call. `fail_apply` / `fail_undo` list the steps whose `apply` / `undo` fails.
    #[derive(Default)]
    struct Fake {
        keyboard: bool,
        fail_apply: Vec<Step>,
        fail_undo: Vec<Step>,
        log: Vec<(&'static str, Step)>,
    }

    impl TermOps for Fake {
        fn apply(&mut self, step: Step) -> io::Result<()> {
            self.log.push(("apply", step));
            if self.fail_apply.contains(&step) {
                Err(io::Error::other(format!("apply {step:?}")))
            } else {
                Ok(())
            }
        }

        fn undo(&mut self, step: Step) -> io::Result<()> {
            self.log.push(("undo", step));
            if self.fail_undo.contains(&step) {
                Err(io::Error::other(format!("undo {step:?}")))
            } else {
                Ok(())
            }
        }

        fn supports_keyboard_enhancement(&mut self) -> bool {
            self.keyboard
        }
    }

    fn undone(fake: &Fake) -> Vec<Step> {
        fake.log
            .iter()
            .filter(|(op, _)| *op == "undo")
            .map(|&(_, step)| step)
            .collect()
    }

    use Step::{AlternateScreen, BracketedPaste, HideCursor, KeyboardEnhancement, RawMode};

    #[test]
    fn enter_applies_all_steps_in_order_when_keyboard_enhancement_is_supported() {
        let mut fake = Fake {
            keyboard: true,
            ..Fake::default()
        };
        let applied = enter_with(&mut fake).unwrap();
        assert_eq!(applied, Step::ENTER_ORDER);
    }

    #[test]
    fn restore_undoes_applied_steps_in_reverse_order() {
        let mut fake = Fake {
            keyboard: true,
            ..Fake::default()
        };
        let mut applied = enter_with(&mut fake).unwrap();
        restore_with(&mut fake, &mut applied).unwrap();
        assert_eq!(
            undone(&fake),
            [
                KeyboardEnhancement,
                HideCursor,
                BracketedPaste,
                AlternateScreen,
                RawMode
            ]
        );
        assert!(applied.is_empty());
    }

    #[test]
    fn keyboard_flags_are_neither_pushed_nor_popped_without_support() {
        let mut fake = Fake::default();
        let mut applied = enter_with(&mut fake).unwrap();
        assert_eq!(applied, [RawMode, AlternateScreen, BracketedPaste, HideCursor]);
        restore_with(&mut fake, &mut applied).unwrap();
        assert!(!fake.log.iter().any(|&(_, step)| step == KeyboardEnhancement));
    }

    #[test]
    fn failed_optional_step_is_skipped_and_never_undone() {
        // The legacy Windows console rejects bracketed paste.
        let mut fake = Fake {
            fail_apply: vec![BracketedPaste],
            ..Fake::default()
        };
        let mut applied = enter_with(&mut fake).unwrap();
        assert_eq!(applied, [RawMode, AlternateScreen, HideCursor]);
        restore_with(&mut fake, &mut applied).unwrap();
        assert_eq!(undone(&fake), [HideCursor, AlternateScreen, RawMode]);
    }

    #[test]
    fn failed_required_step_rolls_back_and_returns_its_error() {
        let mut fake = Fake {
            fail_apply: vec![AlternateScreen],
            ..Fake::default()
        };
        let err = enter_with(&mut fake).unwrap_err();
        assert_eq!(err.to_string(), "apply AlternateScreen");
        assert_eq!(undone(&fake), [RawMode]);
        assert_eq!(
            fake.log.last(),
            Some(&("undo", RawMode)),
            "nothing applied after the failure"
        );
    }

    #[test]
    fn restore_attempts_every_step_and_returns_the_first_error() {
        let mut fake = Fake {
            fail_undo: vec![HideCursor, AlternateScreen],
            ..Fake::default()
        };
        let mut applied = enter_with(&mut fake).unwrap();
        let err = restore_with(&mut fake, &mut applied).unwrap_err();
        assert_eq!(err.to_string(), "undo HideCursor");
        assert_eq!(
            undone(&fake),
            [HideCursor, BracketedPaste, AlternateScreen, RawMode]
        );
    }

    #[test]
    fn second_restore_does_nothing() {
        let mut fake = Fake::default();
        let mut applied = enter_with(&mut fake).unwrap();
        restore_with(&mut fake, &mut applied).unwrap();
        let calls = fake.log.len();
        restore_with(&mut fake, &mut applied).unwrap();
        assert_eq!(fake.log.len(), calls);
    }

    #[test]
    fn panic_hook_restores_only_for_the_owner_thread() {
        let owner = thread::current().id();
        let other = thread::spawn(|| thread::current().id()).join().unwrap();
        let mut active = Some(Active {
            applied: vec![RawMode, AlternateScreen],
            owner,
        });

        assert_eq!(take_if_owner(&mut active, other), None);
        assert!(active.is_some(), "another thread's panic leaves the UI running");

        assert_eq!(
            take_if_owner(&mut active, owner),
            Some(vec![RawMode, AlternateScreen])
        );
        assert!(active.is_none(), "taken, so Drop does not restore twice");
    }
}
