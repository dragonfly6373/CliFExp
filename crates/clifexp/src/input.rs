use clifexp_core::event::AppEvent;
use clifexp_core::input::{KeyCode, KeyInput, KeyModifiers};
use egui::{Event, Key, Modifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellShortcut {
    EditLocation,
    ToggleSidebar,
    NewFolder,
    Properties,
    Shortcuts,
    Settings,
    SearchHome,
}

pub const SHELL_SHORTCUTS: [(ShellShortcut, Key, Modifiers); 9] = [
    (ShellShortcut::EditLocation, Key::L, Modifiers::COMMAND),
    (ShellShortcut::Settings, Key::Comma, Modifiers::COMMAND),
    (ShellShortcut::ToggleSidebar, Key::F9, Modifiers::NONE),
    (
        ShellShortcut::NewFolder,
        Key::N,
        Modifiers::COMMAND.plus(Modifiers::SHIFT),
    ),
    (
        ShellShortcut::SearchHome,
        Key::F,
        Modifiers::COMMAND.plus(Modifiers::SHIFT),
    ),
    (ShellShortcut::Properties, Key::Enter, Modifiers::ALT),
    (
        ShellShortcut::Shortcuts,
        Key::Questionmark,
        Modifiers::COMMAND.plus(Modifiers::SHIFT),
    ),
    (ShellShortcut::Shortcuts, Key::Questionmark, Modifiers::COMMAND),
    (
        ShellShortcut::Shortcuts,
        Key::Slash,
        Modifiers::COMMAND.plus(Modifiers::SHIFT),
    ),
];

pub fn shell_shortcut(key: Key, modifiers: Modifiers) -> Option<ShellShortcut> {
    SHELL_SHORTCUTS
        .iter()
        .find(|(_, k, m)| *k == key && modifiers.matches_exact(*m))
        .map(|(shortcut, ..)| *shortcut)
}

#[derive(Debug, Default)]
pub struct KeyTranslator {
    last_modifiers: Modifiers,
    v_pressed: bool,
    saw_paste: bool,
    pub passthrough: bool,
    pub shell: Vec<ShellShortcut>,
}

impl KeyTranslator {
    pub fn translate(&mut self, event: &Event, out: &mut Vec<AppEvent>) -> bool {
        if self.passthrough {
            self.v_pressed = false;
            self.saw_paste = false;
            return false;
        }
        match event {
            Event::WindowFocused(_) => {
                self.v_pressed = false;
                self.saw_paste = false;
                false
            }
            Event::Key {
                key,
                pressed,
                modifiers,
                ..
            } => {
                self.last_modifiers = *modifiers;
                if is_zoom_shortcut(*key, *modifiers) {
                    return false;
                }
                if let Some(shortcut) = shell_shortcut(*key, *modifiers) {
                    if *pressed {
                        self.shell.push(shortcut);
                    }
                    return true;
                }
                if !*pressed && *key == Key::V {
                    let was_pressed = std::mem::take(&mut self.v_pressed);
                    let had_paste = std::mem::take(&mut self.saw_paste);
                    if !was_pressed && !had_paste && !modifiers.alt && !modifiers.shift {
                        out.push(ctrl_char('v'));
                    }
                    return true;
                }
                if *pressed {
                    if *key == Key::V {
                        self.v_pressed = true;
                        self.saw_paste = false;
                    }
                    if let Some(input) = key_input(*key, *modifiers) {
                        out.push(AppEvent::Key(input));
                    }
                }
                true
            }
            Event::Text(text) => {
                if !(self.last_modifiers.alt && !self.last_modifiers.ctrl) {
                    out.extend(
                        text.chars()
                            .map(|ch| AppEvent::Key(KeyInput::new(KeyCode::Char(ch), KeyModifiers::NONE))),
                    );
                }
                true
            }
            Event::Copy => {
                out.push(ctrl_char('c'));
                true
            }
            Event::Cut => {
                out.push(ctrl_char('x'));
                true
            }
            Event::Paste(text) => {
                self.saw_paste = true;
                out.push(AppEvent::Paste(text.clone()));
                true
            }
            _ => false,
        }
    }
}

pub const fn is_zoom_event(event: &Event) -> bool {
    matches!(event, Event::Key { key, pressed: true, modifiers, .. } if is_zoom_shortcut(*key, *modifiers))
}

pub const fn is_zoom_shortcut(key: Key, modifiers: Modifiers) -> bool {
    modifiers.command && !modifiers.alt && matches!(key, Key::Plus | Key::Equals | Key::Minus | Key::Num0)
}

fn ctrl_char(ch: char) -> AppEvent {
    AppEvent::Key(KeyInput::new(KeyCode::Char(ch), KeyModifiers::CONTROL))
}

pub fn key_input(key: Key, modifiers: Modifiers) -> Option<KeyInput> {
    let mods = key_modifiers(modifiers);
    if let Some(code) = named_code(key, modifiers.shift) {
        return Some(KeyInput::new(code, mods));
    }
    match key_char(key, modifiers.shift) {
        Some(ch) if modifiers.ctrl || modifiers.alt || modifiers.mac_cmd => {
            Some(KeyInput::new(KeyCode::Char(ch), mods))
        }
        Some(_) => None,
        None => Some(KeyInput::new(KeyCode::Unidentified, mods)),
    }
}

pub fn key_modifiers(modifiers: Modifiers) -> KeyModifiers {
    [
        (modifiers.shift, KeyModifiers::SHIFT),
        (modifiers.ctrl, KeyModifiers::CONTROL),
        (modifiers.alt, KeyModifiers::ALT),
        (modifiers.mac_cmd, KeyModifiers::SUPER),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .fold(KeyModifiers::NONE, |acc, (_, m)| acc | m)
}

fn named_code(key: Key, shift: bool) -> Option<KeyCode> {
    let code = match key {
        Key::ArrowDown => KeyCode::Down,
        Key::ArrowLeft => KeyCode::Left,
        Key::ArrowRight => KeyCode::Right,
        Key::ArrowUp => KeyCode::Up,
        Key::Escape => KeyCode::Esc,
        Key::Tab if shift => KeyCode::BackTab,
        Key::Tab => KeyCode::Tab,
        Key::Backspace => KeyCode::Backspace,
        Key::Enter => KeyCode::Enter,
        Key::Insert => KeyCode::Insert,
        Key::Delete => KeyCode::Delete,
        Key::Home => KeyCode::Home,
        Key::End => KeyCode::End,
        Key::PageUp => KeyCode::PageUp,
        Key::PageDown => KeyCode::PageDown,
        _ => return function_key(key).map(KeyCode::F),
    };
    Some(code)
}

fn function_key(key: Key) -> Option<u8> {
    key.name().strip_prefix('F').and_then(|n| n.parse().ok())
}

fn key_char(key: Key, shift: bool) -> Option<char> {
    match key {
        Key::Space => return Some(' '),
        Key::Minus => return Some('-'),
        _ => {}
    }
    let mut chars = key.symbol_or_name().chars();
    let ch = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    Some(if shift {
        ch.to_ascii_uppercase()
    } else {
        ch.to_ascii_lowercase()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use clifexp_core::state::{KeyContext, lookup_key};

    #[test]
    fn shell_shortcuts_collide_with_no_existing_binding() {
        for (shortcut, key, pattern) in SHELL_SHORTCUTS {
            let modifiers = Modifiers {
                ctrl: pattern.ctrl || pattern.command,
                ..pattern
            };
            let input = key_input(key, modifiers).expect("chord maps to a key");
            for ctx in [
                KeyContext::Global,
                KeyContext::Explorer,
                KeyContext::ImageModal,
                KeyContext::DocumentTab,
            ] {
                assert_eq!(lookup_key(ctx, input), None, "{shortcut:?} in {ctx:?}");
            }
            assert_eq!(shell_shortcut(key, modifiers), Some(shortcut));
        }
    }

    #[test]
    fn plain_characters_still_reach_the_cli() {
        for key in [Key::L, Key::N, Key::Enter, Key::F5, Key::A, Key::Slash] {
            for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
                if key == Key::F9 {
                    continue;
                }
                assert_eq!(shell_shortcut(key, modifiers), None, "{key:?} {modifiers:?}");
            }
        }
        assert_eq!(
            shell_shortcut(Key::L, Modifiers::COMMAND.plus(Modifiers::SHIFT)),
            None
        );
        let events = run(&[press(Key::L, Modifiers::NONE), Event::Text("l".to_owned())]);
        assert_eq!(
            events,
            vec![AppEvent::Key(KeyInput::new(
                KeyCode::Char('l'),
                KeyModifiers::NONE
            ))]
        );
    }

    #[test]
    fn shell_shortcuts_are_collected_and_passthrough_leaves_everything_to_egui() {
        let mut translator = KeyTranslator::default();
        let mut out = Vec::new();
        assert!(translator.translate(&press(Key::L, Modifiers::COMMAND | Modifiers::CTRL), &mut out));
        assert!(translator.translate(&press(Key::F9, Modifiers::NONE), &mut out));
        assert!(out.is_empty());
        assert_eq!(
            translator.shell,
            [ShellShortcut::EditLocation, ShellShortcut::ToggleSidebar]
        );
        translator.passthrough = true;
        assert!(!translator.translate(&press(Key::Q, Modifiers::NONE), &mut out));
        assert!(!translator.translate(&Event::Text("q".to_owned()), &mut out));
        assert!(out.is_empty());
    }

    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn run(events: &[Event]) -> Vec<AppEvent> {
        let mut translator = KeyTranslator::default();
        let mut out = Vec::new();
        for event in events {
            assert!(translator.translate(event, &mut out));
        }
        out
    }

    fn key(code: KeyCode, modifiers: KeyModifiers) -> AppEvent {
        AppEvent::Key(KeyInput::new(code, modifiers))
    }

    #[test]
    fn plain_text_keys_come_from_text_events_only() {
        let out = run(&[
            press(Key::J, Modifiers::NONE),
            Event::Text("j".into()),
            press(Key::G, Modifiers::SHIFT),
            Event::Text("G".into()),
            press(Key::Colon, Modifiers::SHIFT),
            Event::Text(":".into()),
        ]);
        assert_eq!(
            out,
            vec![
                key(KeyCode::Char('j'), KeyModifiers::NONE),
                key(KeyCode::Char('G'), KeyModifiers::NONE),
                key(KeyCode::Char(':'), KeyModifiers::NONE),
            ]
        );
    }

    #[test]
    fn ctrl_and_alt_chords_come_from_key_events() {
        let out = run(&[
            press(Key::D, Modifiers::CTRL),
            press(Key::Num3, Modifiers::ALT),
            Event::Text("3".into()),
            press(Key::Period, Modifiers::ALT),
            press(Key::Minus, Modifiers::ALT),
        ]);
        assert_eq!(
            out,
            vec![
                key(KeyCode::Char('d'), KeyModifiers::CONTROL),
                key(KeyCode::Char('3'), KeyModifiers::ALT),
                key(KeyCode::Char('.'), KeyModifiers::ALT),
                key(KeyCode::Char('-'), KeyModifiers::ALT),
            ]
        );
    }

    #[test]
    fn zoom_shortcuts_are_left_for_egui() {
        let mut translator = KeyTranslator::default();
        let mut out = Vec::new();
        for key in [Key::Plus, Key::Equals, Key::Minus, Key::Num0] {
            assert!(!translator.translate(&press(key, Modifiers::COMMAND), &mut out));
            assert!(!translator.translate(&press(key, Modifiers::COMMAND | Modifiers::SHIFT), &mut out));
        }
        assert!(out.is_empty());
        assert!(translator.translate(&press(Key::Minus, Modifiers::NONE), &mut out));
        assert!(translator.translate(&press(Key::Equals, Modifiers::CTRL | Modifiers::ALT), &mut out));
    }

    #[test]
    fn altgr_text_is_kept_when_ctrl_and_alt_are_both_held() {
        let altgr = Modifiers {
            alt: true,
            ctrl: true,
            ..Modifiers::NONE
        };
        let out = run(&[press(Key::Q, altgr), Event::Text("@".into())]);
        assert_eq!(out.last(), Some(&key(KeyCode::Char('@'), KeyModifiers::NONE)));
    }

    #[test]
    fn named_keys_tab_backtab_and_function_keys() {
        let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
        let out = run(&[
            press(Key::Tab, Modifiers::CTRL),
            press(Key::Tab, ctrl_shift),
            press(Key::Escape, Modifiers::NONE),
            press(Key::F5, Modifiers::NONE),
            press(Key::ArrowLeft, Modifiers::ALT),
            press(Key::BrowserBack, Modifiers::NONE),
        ]);
        assert_eq!(
            out,
            vec![
                key(KeyCode::Tab, KeyModifiers::CONTROL),
                key(KeyCode::BackTab, KeyModifiers::CONTROL | KeyModifiers::SHIFT),
                key(KeyCode::Esc, KeyModifiers::NONE),
                key(KeyCode::F(5), KeyModifiers::NONE),
                key(KeyCode::Left, KeyModifiers::ALT),
                key(KeyCode::Unidentified, KeyModifiers::NONE),
            ]
        );
    }

    #[test]
    fn releases_are_consumed_without_events_and_repeats_are_presses() {
        let release = Event::Key {
            key: Key::J,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let repeat = Event::Key {
            key: Key::ArrowDown,
            physical_key: None,
            pressed: true,
            repeat: true,
            modifiers: Modifiers::NONE,
        };
        assert_eq!(
            run(&[release, repeat]),
            vec![key(KeyCode::Down, KeyModifiers::NONE)]
        );
    }

    #[test]
    fn clipboard_events_map_to_ctrl_keys_and_paste() {
        let out = run(&[Event::Copy, Event::Cut, Event::Paste("a b".into())]);
        assert_eq!(
            out,
            vec![
                key(KeyCode::Char('c'), KeyModifiers::CONTROL),
                key(KeyCode::Char('x'), KeyModifiers::CONTROL),
                AppEvent::Paste("a b".into()),
            ]
        );

        let ctrl_cmd = Modifiers::COMMAND | Modifiers::CTRL;
        let v_release = Event::Key {
            key: Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: ctrl_cmd,
        };
        assert_eq!(
            run(&[Event::Paste("text".into()), v_release.clone()]),
            vec![AppEvent::Paste("text".into())]
        );
        let v_release_none = Event::Key {
            key: Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        assert_eq!(
            run(&[
                press(Key::V, Modifiers::NONE),
                Event::Text("v".into()),
                v_release_none.clone()
            ]),
            vec![key(KeyCode::Char('v'), KeyModifiers::NONE)]
        );
        assert_eq!(
            run(&[v_release]),
            vec![key(KeyCode::Char('v'), KeyModifiers::CONTROL)]
        );
        assert_eq!(
            run(&[v_release_none]),
            vec![key(KeyCode::Char('v'), KeyModifiers::CONTROL)]
        );
    }

    #[test]
    fn pointer_events_are_left_to_egui() {
        let mut out = Vec::new();
        assert!(!KeyTranslator::default().translate(&Event::PointerGone, &mut out));
        assert!(out.is_empty());
    }

    #[test]
    fn mac_cmd_maps_to_super() {
        let cmd = Modifiers {
            mac_cmd: true,
            command: true,
            ..Modifiers::NONE
        };
        assert_eq!(
            key_input(Key::W, cmd),
            Some(KeyInput::new(KeyCode::Char('w'), KeyModifiers::SUPER))
        );
    }
}
