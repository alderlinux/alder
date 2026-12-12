//! `appearance.toml`: how the desk looks. The keys are laid out so that fonts (`fonts.interface`),
//! the icon theme, the cursor and the wallpaper (#594) join without a rename.

use crate::config::Config;
use crate::schema::{Area, Fallback, Key, Schema};
use crate::value::Kind;

pub const AREA: Area = Area::new("appearance");

/// `style`: `"light"` or `"dark"`.
pub static STYLE: Key = Key {
    path: "style",
    kind: Kind::OneOf(&["light", "dark"]),
    fallback: Fallback::Text("light"),
    description: "The colour style of the desk and every app: \"light\" or \"dark\".",
    earlier: &[],
};

/// `accent`: the name of one of the tokens' accents.
pub static ACCENT: Key = Key {
    path: "accent",
    kind: Kind::Accent,
    fallback: Fallback::Accent,
    description: "The accent colour, by name.",
    earlier: &[],
};

static KEYS: [Key; 2] = [STYLE, ACCENT];

pub static SCHEMA: Schema = Schema::new(AREA, &KEYS);

/// The colour style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Light,
    Dark,
}

/// The style in a configuration of this area (light if it holds anything else).
pub fn style(config: &Config) -> Style {
    match config.text(&STYLE).as_str() {
        "dark" => Style::Dark,
        _ => Style::Light,
    }
}

/// The accent's name in a configuration of this area.
pub fn accent(config: &Config) -> String {
    config.text(&ACCENT)
}
