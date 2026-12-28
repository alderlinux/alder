//! What the user chose, and the palette that follows from it.

use alder_tokens::{Palette, Rgba, Tokens};

use crate::colour::{contrast, mix, most_legible};

/// Light or dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Light,
    Dark,
}

/// The user's accent choice. There is one light palette and one dark one, warm charcoal (owner
/// decision, 12 December 2026); the accent is the only thing a choice varies. The default is the
/// tokens' own, copper.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Choice {
    pub accent: String,
}

impl Choice {
    /// The tokens' defaults.
    pub fn defaults(tokens: &Tokens) -> Self {
        Self {
            accent: tokens.accent_names().1.to_owned(),
        }
    }

    /// Whether the accent is one the tokens define.
    pub fn is_known(&self, tokens: &Tokens) -> bool {
        tokens.accent(&self.accent).is_some()
    }
}

/// The complete palette for a mode under a choice, or `None` for an accent the tokens do not define.
/// The default accent leaves the tokens untouched; another replaces `accent`, `accent-hover`,
/// `accent-ink`, `accent-soft` and `accent-text` (see [`with_accent`]).
pub fn palette(tokens: &Tokens, mode: Mode, choice: &Choice) -> Option<Palette> {
    let base = match mode {
        Mode::Light => tokens.light.clone(),
        Mode::Dark => tokens.dark.clone(),
    };
    let (light_accent, dark_accent) = tokens.accent(&choice.accent)?;
    if choice.accent == tokens.accent_names().1 {
        return Some(base);
    }
    let accent = match mode {
        Mode::Light => light_accent,
        Mode::Dark => dark_accent,
    };
    Some(with_accent(base, accent))
}

/// A palette with its accent replaced by `accent`. The tokens give the accent only; the rest is
/// derived: hover is the accent a tenth of the way to ink, ink on the accent is whichever of the
/// palette's two inks reads better, the soft fill keeps the palette's own alpha, and the text
/// colour moves towards ink until it reads on the paper at 4.5:1.
pub fn with_accent(p: Palette, accent: Rgba) -> Palette {
    let (ink, paper) = (p.get("ink"), p.get("paper"));
    let alpha = p.get("accent-soft").a;
    let border_alpha = p.get("accent-border").a;
    let on = most_legible(accent, &[p.get("accent-ink"), p.get("ink")]);
    let mut text = accent;
    let mut step = 0u16;
    while contrast(text, paper) < 4.5 && step < 1000 {
        step = step.saturating_add(50);
        text = mix(accent, ink, step);
    }
    p.with("accent", accent)
        .with("accent-hover", mix(accent, ink, 110))
        .with("accent-ink", on)
        .with("accent-soft", Rgba { a: alpha, ..accent })
        .with(
            "accent-border",
            Rgba {
                a: border_alpha,
                ..accent
            },
        )
        .with("accent-text", text)
}
