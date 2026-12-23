use std::ops::{BitOr, BitOrAssign, Sub};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyCode {
    Char(char),
    Enter,
    Esc,
    Tab,
    BackTab,
    Backspace,
    Delete,
    Insert,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
    Unidentified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct KeyModifiers(u8);

impl KeyModifiers {
    pub const NONE: Self = Self(0);
    pub const SHIFT: Self = Self(1);
    pub const CONTROL: Self = Self(1 << 1);
    pub const ALT: Self = Self(1 << 2);
    pub const SUPER: Self = Self(1 << 3);

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn difference(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

impl BitOr for KeyModifiers {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl BitOrAssign for KeyModifiers {
    fn bitor_assign(&mut self, rhs: Self) {
        *self = self.union(rhs);
    }
}

impl Sub for KeyModifiers {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        self.difference(rhs)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum KeyKind {
    #[default]
    Press,
    Repeat,
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyInput {
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
    pub kind: KeyKind,
}

impl KeyInput {
    pub const fn new(code: KeyCode, modifiers: KeyModifiers) -> Self {
        Self {
            code,
            modifiers,
            kind: KeyKind::Press,
        }
    }

    #[must_use]
    pub const fn with_kind(self, kind: KeyKind) -> Self {
        Self { kind, ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifier_set_operations() {
        let ctrl_shift = KeyModifiers::CONTROL | KeyModifiers::SHIFT;
        assert!(ctrl_shift.contains(KeyModifiers::CONTROL));
        assert!(ctrl_shift.contains(KeyModifiers::CONTROL.union(KeyModifiers::SHIFT)));
        assert!(!ctrl_shift.contains(KeyModifiers::ALT));
        assert!(ctrl_shift.intersects(KeyModifiers::SHIFT | KeyModifiers::ALT));
        assert!(!ctrl_shift.intersects(KeyModifiers::ALT | KeyModifiers::SUPER));
        assert_eq!(ctrl_shift - KeyModifiers::SHIFT, KeyModifiers::CONTROL);
        assert!((KeyModifiers::ALT - KeyModifiers::ALT).is_empty());
        assert!(KeyModifiers::NONE.contains(KeyModifiers::NONE));
        let mut m = KeyModifiers::NONE;
        m |= KeyModifiers::SUPER;
        assert_eq!(m.bits(), KeyModifiers::SUPER.bits());
    }

    #[test]
    fn new_key_input_is_a_press() {
        let key = KeyInput::new(KeyCode::Char('q'), KeyModifiers::NONE);
        assert_eq!(key.kind, KeyKind::Press);
        assert_eq!(key.with_kind(KeyKind::Release).kind, KeyKind::Release);
    }
}
