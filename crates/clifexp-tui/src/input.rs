use std::io;
use std::thread;

use clifexp_core::event::AppEvent;
use clifexp_core::input::{KeyCode, KeyInput, KeyKind, KeyModifiers};
use crossbeam_channel::Sender;
use crossterm::event::{self as term_event, Event, KeyEvent, KeyEventKind};

pub fn key_input(key: KeyEvent) -> KeyInput {
    KeyInput {
        code: key_code(key.code),
        modifiers: key_modifiers(key.modifiers),
        kind: key_kind(key.kind),
    }
}

fn key_code(code: term_event::KeyCode) -> KeyCode {
    use term_event::KeyCode as C;
    match code {
        C::Char(ch) => KeyCode::Char(ch),
        C::Enter => KeyCode::Enter,
        C::Esc => KeyCode::Esc,
        C::Tab => KeyCode::Tab,
        C::BackTab => KeyCode::BackTab,
        C::Backspace => KeyCode::Backspace,
        C::Delete => KeyCode::Delete,
        C::Insert => KeyCode::Insert,
        C::Left => KeyCode::Left,
        C::Right => KeyCode::Right,
        C::Up => KeyCode::Up,
        C::Down => KeyCode::Down,
        C::Home => KeyCode::Home,
        C::End => KeyCode::End,
        C::PageUp => KeyCode::PageUp,
        C::PageDown => KeyCode::PageDown,
        C::F(n) => KeyCode::F(n),
        _ => KeyCode::Unidentified,
    }
}

fn key_modifiers(modifiers: term_event::KeyModifiers) -> KeyModifiers {
    use term_event::KeyModifiers as M;
    [
        (M::SHIFT, KeyModifiers::SHIFT),
        (M::CONTROL, KeyModifiers::CONTROL),
        (M::ALT, KeyModifiers::ALT),
        (M::SUPER, KeyModifiers::SUPER),
    ]
    .into_iter()
    .filter(|(term, _)| modifiers.contains(*term))
    .fold(KeyModifiers::NONE, |acc, (_, core)| acc | core)
}

fn key_kind(kind: KeyEventKind) -> KeyKind {
    match kind {
        KeyEventKind::Press => KeyKind::Press,
        KeyEventKind::Repeat => KeyKind::Repeat,
        KeyEventKind::Release => KeyKind::Release,
    }
}

pub fn spawn_input_thread(
    tx: Sender<AppEvent>,
    on_key: impl Fn(&KeyInput) + Send + 'static,
) -> io::Result<()> {
    thread::Builder::new().name("input".into()).spawn(move || {
        loop {
            let event = match term_event::read() {
                Ok(Event::Key(key)) => {
                    let key = key_input(key);
                    on_key(&key);
                    AppEvent::Key(key)
                }
                Ok(Event::Resize(w, h)) => AppEvent::Resize(w, h),
                Ok(Event::Paste(text)) => AppEvent::Paste(text),
                Ok(_) => continue,
                Err(err) => {
                    let _ = tx.send(AppEvent::InputError(err.to_string()));
                    break;
                }
            };
            if tx.send(event).is_err() {
                break;
            }
        }
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode as TermCode, KeyEventState, KeyModifiers as TermMods};

    use super::*;

    #[test]
    fn maps_codes_modifiers_and_kind() {
        let key = KeyEvent {
            code: TermCode::Char('t'),
            modifiers: TermMods::CONTROL | TermMods::SHIFT,
            kind: KeyEventKind::Release,
            state: KeyEventState::NONE,
        };
        assert_eq!(
            key_input(key),
            KeyInput::new(KeyCode::Char('t'), KeyModifiers::CONTROL | KeyModifiers::SHIFT)
                .with_kind(KeyKind::Release)
        );
        assert_eq!(
            key_input(KeyEvent::new(TermCode::F(5), TermMods::NONE)),
            KeyInput::new(KeyCode::F(5), KeyModifiers::NONE)
        );
        assert_eq!(
            key_input(KeyEvent::new(TermCode::BackTab, TermMods::SHIFT | TermMods::ALT)),
            KeyInput::new(KeyCode::BackTab, KeyModifiers::SHIFT | KeyModifiers::ALT)
        );
        assert_eq!(
            key_input(KeyEvent::new(TermCode::Tab, TermMods::SUPER)).modifiers,
            KeyModifiers::SUPER
        );
    }

    #[test]
    fn unsupported_keys_and_modifiers_are_dropped_to_neutral_values() {
        let key = key_input(KeyEvent::new(
            TermCode::CapsLock,
            TermMods::HYPER | TermMods::META,
        ));
        assert_eq!(key.code, KeyCode::Unidentified);
        assert!(key.modifiers.is_empty());
        assert_eq!(key.kind, KeyKind::Press);
    }
}
