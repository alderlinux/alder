//! A KDE colour scheme (`*.colors`) from the tokens.
//!
//! KWin draws the window decorations and Plasma's services draw their dialogs from the colour
//! scheme named in `kdeglobals`, so this file is what makes the KDE-drawn pieces of the desk wear
//! Alder's paper, ink and accent. Colours only; the file holds `r,g,b` triples and names.

use alder_tokens::{Palette, Rgba, Tokens};

use crate::choice::{Choice, Mode, palette};
use crate::colour::composite;

fn triple(c: Rgba) -> String {
    format!("{},{},{}", c.r, c.g, c.b)
}

/// The scheme's display name, which `kdeglobals` refers to.
pub fn scheme_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Light => "Alder Light",
        Mode::Dark => "Alder Dark",
    }
}

/// One `[Colors:*]` group.
struct Group<'a> {
    name: &'a str,
    background: Rgba,
    alternate: Rgba,
    foreground: Rgba,
    inactive: Rgba,
    active: Rgba,
}

fn section(p: &Palette, g: &Group) -> String {
    let t = |name: &str| triple(p.get(name));
    format!(
        "[Colors:{name}]\n\
         BackgroundNormal={bg}\n\
         BackgroundAlternate={alt}\n\
         DecorationFocus={focus}\n\
         DecorationHover={focus}\n\
         ForegroundNormal={fg}\n\
         ForegroundInactive={inactive}\n\
         ForegroundActive={active}\n\
         ForegroundLink={link}\n\
         ForegroundVisited={visited}\n\
         ForegroundNegative={neg}\n\
         ForegroundNeutral={neu}\n\
         ForegroundPositive={pos}\n\n",
        name = g.name,
        bg = triple(g.background),
        alt = triple(g.alternate),
        focus = t("accent"),
        fg = triple(g.foreground),
        inactive = triple(g.inactive),
        active = triple(g.active),
        link = t("info"),
        visited = t("brand-2"),
        neg = t("danger"),
        neu = t("warn"),
        pos = t("ok"),
    )
}

/// The colour scheme for a mode under a choice, or `None` for a name the tokens do not define.
pub fn colour_scheme(tokens: &Tokens, choice: &Choice, mode: Mode) -> Option<String> {
    let p = palette(tokens, mode, choice)?;
    let paper = p.get("paper");
    let button = composite(p.get("fill-2"), paper);
    let plain = |name, bg: &str, alt: &str| Group {
        name,
        background: p.get(bg),
        alternate: p.get(alt),
        foreground: p.get("ink"),
        inactive: p.get("ink-3"),
        active: p.get("accent-text"),
    };
    let on_accent = p.get("accent-ink");
    let groups = [
        plain("Window", "paper", "paper-side"),
        plain("View", "paper-raised", "paper"),
        plain("Tooltip", "paper-raised", "paper"),
        plain("Complementary", "paper-sunken", "paper-side"),
        plain("Header", "paper", "paper-side"),
        Group {
            background: button,
            alternate: composite(p.get("fill-3"), paper),
            ..plain("Button", "paper", "paper")
        },
        Group {
            name: "Selection",
            background: p.get("accent"),
            alternate: p.get("accent-hover"),
            foreground: on_accent,
            inactive: on_accent,
            active: on_accent,
        },
    ];
    let mut s = format!(
        "{}\n\n[General]\nName={}\nColorScheme={}\n\n",
        crate::GENERATED_INI_COMMENT,
        scheme_name(mode),
        scheme_name(mode).replace(' ', "")
    );
    for g in &groups {
        s.push_str(&section(&p, g));
    }
    s.push_str(&format!(
        "[WM]\nactiveBackground={}\nactiveForeground={}\ninactiveBackground={}\ninactiveForeground={}\nactiveBlend={}\ninactiveBlend={}\n",
        triple(p.get("paper")),
        triple(p.get("ink")),
        triple(p.get("paper-side")),
        triple(p.get("ink-3")),
        triple(p.get("ink")),
        triple(p.get("ink-3")),
    ));
    Some(s)
}
