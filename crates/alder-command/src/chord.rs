use core::fmt;

use alder_view::{Keycap, ViewError};

use crate::ChordError;

const NAMED: [&str; 28] = [
    "Enter",
    "Esc",
    "Tab",
    "Space",
    "Backspace",
    "Delete",
    "Insert",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Up",
    "Down",
    "Left",
    "Right",
    "Comma",
    "Period",
    "Slash",
    "Semicolon",
    "Quote",
    "Backquote",
    "Minus",
    "Equal",
    "Plus",
    "BracketLeft",
    "BracketRight",
    "Backslash",
    "Print",
];
const ALIASES: [(&str, &str); 2] = [("escape", "Esc"), ("return", "Enter")];

/// The key of a chord in its canonical spelling: `P`, `7`, `F5`, `Enter`, `PageDown`.
fn canonical_key(token: &str) -> Option<String> {
    let mut chars = token.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return (c.is_ascii_alphanumeric()).then(|| c.to_ascii_uppercase().to_string());
    }
    if let Some(n) = token.strip_prefix(['F', 'f']) {
        let digits = !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && !n.starts_with('0');
        if digits {
            return n
                .parse::<u8>()
                .ok()
                .filter(|n| (1..=24).contains(n))
                .map(|n| format!("F{n}"));
        }
    }
    let lower = token.to_ascii_lowercase();
    for (alias, name) in ALIASES {
        if lower == alias {
            return Some(name.to_string());
        }
    }
    NAMED
        .iter()
        .find(|name| name.to_ascii_lowercase() == lower)
        .map(|name| (*name).to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Super,
}

fn modifier(token: &str) -> Option<Modifier> {
    match token.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Some(Modifier::Ctrl),
        "alt" => Some(Modifier::Alt),
        "shift" => Some(Modifier::Shift),
        "super" | "meta" => Some(Modifier::Super),
        _ => None,
    }
}

/// A key combination as shown on a keycap: `Ctrl+Shift+P`, `F2`, `Alt+Left`.
///
/// Parsing accepts any case and any modifier order and `Control`, `Meta`, `Escape` and
/// `Return` as aliases; formatting is canonical: modifiers in the order Ctrl, Alt, Shift,
/// Super, then the key, so `parse(format(c)) == c` and two spellings of one chord are
/// equal. `+` is the separator, so the plus key is spelled `Plus`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Chord {
    ctrl: bool,
    alt: bool,
    shift: bool,
    logo: bool,
    key: String,
}

impl Chord {
    /// Parses the keycap form.
    pub fn parse(text: &str) -> Result<Self, ChordError> {
        if text.is_empty() {
            return Err(ChordError::Empty);
        }
        let parts: Vec<&str> = text.split('+').collect();
        let Some((last, mods)) = parts.split_last() else {
            return Err(ChordError::Empty);
        };
        let mut chord = Self {
            ctrl: false,
            alt: false,
            shift: false,
            logo: false,
            key: String::new(),
        };
        for token in mods {
            if token.is_empty() {
                return Err(ChordError::NoKey);
            }
            let m =
                modifier(token).ok_or_else(|| ChordError::NotAModifier((*token).to_string()))?;
            let slot = match m {
                Modifier::Ctrl => &mut chord.ctrl,
                Modifier::Alt => &mut chord.alt,
                Modifier::Shift => &mut chord.shift,
                Modifier::Super => &mut chord.logo,
            };
            if *slot {
                return Err(ChordError::DuplicateModifier((*token).to_string()));
            }
            *slot = true;
        }
        if last.is_empty() || modifier(last).is_some() {
            return Err(ChordError::NoKey);
        }
        chord.key =
            canonical_key(last).ok_or_else(|| ChordError::UnknownKey((*last).to_string()))?;
        Ok(chord)
    }

    /// The parts as printed, in canonical order: `["Ctrl", "Shift", "P"]`.
    pub fn parts(&self) -> Vec<&str> {
        let mut parts = Vec::new();
        for (on, name) in [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.logo, "Super"),
        ] {
            if on {
                parts.push(name);
            }
        }
        parts.push(&self.key);
        parts
    }

    /// The parts as keycaps for a [`PaletteEntry`](alder_view::PaletteEntry).
    pub fn keycaps(&self) -> Result<Vec<Keycap>, ViewError> {
        self.parts().into_iter().map(Keycap::new).collect()
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.parts().join("+"))
    }
}
