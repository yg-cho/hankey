//! Parses key bindings written the way Spectacle stores them, such as `alt+cmd+left`:
//! modifiers and one key joined by `+`, in any order, case ignored.

use std::fmt;
use std::ops::BitOr;

/// A Carbon modifier mask (`cmdKey`, `shiftKey`, `optionKey`, `controlKey`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Modifiers(u32);

impl Modifiers {
    pub const CMD: Modifiers = Modifiers(1 << 8);
    pub const SHIFT: Modifiers = Modifiers(1 << 9);
    pub const ALT: Modifiers = Modifiers(1 << 11);
    pub const CTRL: Modifiers = Modifiers(1 << 12);

    pub fn bits(self) -> u32 {
        self.0
    }

    fn has(self, other: Modifiers) -> bool {
        self.0 & other.0 == other.0
    }
}

impl BitOr for Modifiers {
    type Output = Modifiers;

    fn bitor(self, other: Modifiers) -> Modifiers {
        Modifiers(self.0 | other.0)
    }
}

/// Spectacle's spelling and order.
const MODIFIER_NAMES: [(&str, Modifiers); 4] = [
    ("ctrl", Modifiers::CTRL),
    ("alt", Modifiers::ALT),
    ("shift", Modifiers::SHIFT),
    ("cmd", Modifiers::CMD),
];

/// Key names and their virtual key codes (`kVK_*`). Character keys use the ANSI
/// (US QWERTY) positions.
const KEY_NAMES: [(&str, u32); 100] = [
    ("a", 0x00),
    ("s", 0x01),
    ("d", 0x02),
    ("f", 0x03),
    ("h", 0x04),
    ("g", 0x05),
    ("z", 0x06),
    ("x", 0x07),
    ("c", 0x08),
    ("v", 0x09),
    ("b", 0x0B),
    ("q", 0x0C),
    ("w", 0x0D),
    ("e", 0x0E),
    ("r", 0x0F),
    ("y", 0x10),
    ("t", 0x11),
    ("1", 0x12),
    ("2", 0x13),
    ("3", 0x14),
    ("4", 0x15),
    ("6", 0x16),
    ("5", 0x17),
    ("=", 0x18),
    ("9", 0x19),
    ("7", 0x1A),
    ("-", 0x1B),
    ("8", 0x1C),
    ("0", 0x1D),
    ("]", 0x1E),
    ("o", 0x1F),
    ("u", 0x20),
    ("[", 0x21),
    ("i", 0x22),
    ("p", 0x23),
    ("return", 0x24),
    ("l", 0x25),
    ("j", 0x26),
    ("'", 0x27),
    ("k", 0x28),
    (";", 0x29),
    ("\\", 0x2A),
    (",", 0x2B),
    ("/", 0x2C),
    ("n", 0x2D),
    ("m", 0x2E),
    (".", 0x2F),
    ("tab", 0x30),
    ("space", 0x31),
    ("`", 0x32),
    ("delete", 0x33),
    ("escape", 0x35),
    ("f17", 0x40),
    ("keypaddecimal", 0x41),
    ("keypadmultiply", 0x43),
    ("keypadplus", 0x45),
    ("keypadclear", 0x47),
    ("keypaddivide", 0x4B),
    ("keypadenter", 0x4C),
    ("keypadminus", 0x4E),
    ("f18", 0x4F),
    ("f19", 0x50),
    ("keypadequals", 0x51),
    ("keypad0", 0x52),
    ("keypad1", 0x53),
    ("keypad2", 0x54),
    ("keypad3", 0x55),
    ("keypad4", 0x56),
    ("keypad5", 0x57),
    ("keypad6", 0x58),
    ("keypad7", 0x59),
    ("f20", 0x5A),
    ("keypad8", 0x5B),
    ("keypad9", 0x5C),
    ("f5", 0x60),
    ("f6", 0x61),
    ("f7", 0x62),
    ("f3", 0x63),
    ("f8", 0x64),
    ("f9", 0x65),
    ("f11", 0x67),
    ("f13", 0x69),
    ("f16", 0x6A),
    ("f14", 0x6B),
    ("f10", 0x6D),
    ("f12", 0x6F),
    ("f15", 0x71),
    ("help", 0x72),
    ("home", 0x73),
    ("pageup", 0x74),
    ("forwarddelete", 0x75),
    ("f4", 0x76),
    ("end", 0x77),
    ("f2", 0x78),
    ("pagedown", 0x79),
    ("f1", 0x7A),
    ("left", 0x7B),
    ("right", 0x7C),
    ("down", 0x7D),
    ("up", 0x7E),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub key_code: u32,
    pub modifiers: Modifiers,
}

#[derive(Debug, PartialEq, Eq)]
pub enum KeyError {
    UnknownName(String),
    MissingKey,
    SecondKey(String),
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            KeyError::UnknownName(name) => write!(f, "unknown key or modifier `{name}`"),
            KeyError::MissingKey => write!(f, "no key after the modifiers"),
            KeyError::SecondKey(name) => write!(f, "second key `{name}`, only one is allowed"),
        }
    }
}

pub fn parse(text: &str) -> Result<Binding, KeyError> {
    let mut modifiers = Modifiers::default();
    let mut key_code = None;
    for token in text.split('+') {
        let token = token.trim().to_ascii_lowercase();
        if let Some(&(_, m)) = MODIFIER_NAMES.iter().find(|(n, _)| *n == token) {
            modifiers = modifiers | m;
        } else if let Some(&(_, code)) = KEY_NAMES.iter().find(|(n, _)| *n == token) {
            if key_code.replace(code).is_some() {
                return Err(KeyError::SecondKey(token));
            }
        } else {
            return Err(KeyError::UnknownName(token));
        }
    }
    let key_code = key_code.ok_or(KeyError::MissingKey)?;
    Ok(Binding {
        key_code,
        modifiers,
    })
}

impl fmt::Display for Binding {
    /// Spectacle's form: modifiers in ctrl, alt, shift, cmd order, then the key.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (name, m) in MODIFIER_NAMES {
            if self.modifiers.has(m) {
                write!(f, "{name}+")?;
            }
        }
        let key = KEY_NAMES
            .iter()
            .find(|(_, code)| *code == self.key_code)
            .map_or("?", |(name, _)| name);
        f.write_str(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::ACTIONS;

    #[test]
    fn parses_modifiers_in_any_order_and_case() {
        let a = parse("alt+cmd+left").unwrap();
        let b = parse("CMD+Alt+LEFT").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.key_code, 0x7B);
        assert_eq!(a.modifiers.bits(), (1 << 8) | (1 << 11));
    }

    #[test]
    fn letters_use_ansi_key_codes() {
        assert_eq!(parse("alt+cmd+z").unwrap().key_code, 0x06);
        assert_eq!(parse("alt+cmd+f").unwrap().key_code, 0x03);
        assert_eq!(parse("alt+cmd+c").unwrap().key_code, 0x08);
    }

    #[test]
    fn all_four_modifiers_and_a_function_key() {
        let b = parse("ctrl+alt+shift+cmd+f13").unwrap();
        assert_eq!(b.key_code, 0x69);
        assert_eq!(
            b.modifiers.bits(),
            (1 << 8) | (1 << 9) | (1 << 11) | (1 << 12)
        );
    }

    #[test]
    fn rejects_unknown_missing_and_extra_keys() {
        assert_eq!(
            parse("alt+hyper+left"),
            Err(KeyError::UnknownName("hyper".into()))
        );
        assert_eq!(parse("alt+cmd"), Err(KeyError::MissingKey));
        assert_eq!(parse(""), Err(KeyError::UnknownName(String::new())));
        assert_eq!(
            parse("alt+left+right"),
            Err(KeyError::SecondKey("right".into()))
        );
    }

    #[test]
    fn displays_in_spectacle_form() {
        let b = parse("cmd+shift+alt+z").unwrap();
        assert_eq!(b.to_string(), "alt+shift+cmd+z");
    }

    #[test]
    fn every_default_binding_parses_and_prints_back_unchanged() {
        for spec in &ACTIONS {
            let b = parse(spec.default_binding).unwrap();
            assert_eq!(b.to_string(), spec.default_binding);
        }
    }

    #[test]
    fn key_names_and_codes_are_unique() {
        for (i, (name, code)) in KEY_NAMES.iter().enumerate() {
            for (other_name, other_code) in &KEY_NAMES[i + 1..] {
                assert_ne!(name, other_name);
                assert_ne!(code, other_code);
            }
        }
    }
}
