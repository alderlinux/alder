//! `appearance.toml`: how the desk looks.
//!
//! What Settings must cover (#283) and is Alder's to store is here: style and accent, fonts and
//! text rendering, the icon and cursor themes, the wallpaper. Legacy GTK 3 and Qt apps follow
//! these choices through the derived files (#598), with no toggle of their own.

use crate::config::Config;
use crate::schema::{Area, Fallback, Key, Schema};
use crate::value::Kind;

pub const AREA: Area = Area::new("appearance");

/// `style`: `"light"`, `"dark"`, or `"auto"` (follow the sun: dark from an hour before sunset to sunrise).
pub static STYLE: Key = Key {
    path: "style",
    kind: Kind::OneOf(&["light", "dark", "auto"]),
    fallback: Fallback::Text("light"),
    description: "The colour style of the desk and every app: \"light\", \"dark\", or \"auto\" to follow the sun (dark from an hour before sunset to sunrise).",
    earlier: &[],
};

/// `frost`: whether shell surfaces are translucent (the taskbar and panels).
pub static FROST: Key = Key {
    path: "frost",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "Whether the taskbar and panels are frosted (translucent). Off makes them opaque; windows are always opaque.",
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

pub static ICON_THEME: Key = Key {
    path: "icon_theme",
    kind: Kind::Text,
    fallback: Fallback::Text("breeze"),
    description: "The icon theme, by its folder name under /usr/share/icons.",
    earlier: &[],
};

pub static FONT_INTERFACE: Key = Key {
    path: "fonts.interface",
    kind: Kind::Font,
    fallback: Fallback::Text("Inter 11"),
    description: "The font of controls and menus, with its size in points.",
    earlier: &[],
};
pub static FONT_DOCUMENT: Key = Key {
    path: "fonts.document",
    kind: Kind::Font,
    fallback: Fallback::Text("Inter 11"),
    description: "The font for reading and writing documents, with its size in points.",
    earlier: &[],
};
pub static FONT_MONOSPACE: Key = Key {
    path: "fonts.monospace",
    kind: Kind::Font,
    fallback: Fallback::Text("JetBrains Mono 11"),
    description: "The fixed-width font of terminals and code, with its size in points.",
    earlier: &[],
};
pub static TEXT_SCALE: Key = Key {
    path: "fonts.scale",
    kind: Kind::Num { min: 0.5, max: 3.0 },
    fallback: Fallback::Num(1.0),
    description: "Scales all text: 1.0 is the sizes above, 1.25 is a quarter larger.",
    earlier: &[],
};
pub static HINTING: Key = Key {
    path: "fonts.hinting",
    kind: Kind::OneOf(&["none", "slight", "medium", "full"]),
    fallback: Fallback::Text("slight"),
    description: "How strongly glyph outlines are fitted to the pixel grid.",
    earlier: &[],
};
pub static ANTIALIASING: Key = Key {
    path: "fonts.antialiasing",
    kind: Kind::OneOf(&["none", "grayscale", "rgba"]),
    fallback: Fallback::Text("grayscale"),
    description: "How glyph edges are smoothed: \"rgba\" uses the screen's sub-pixels.",
    earlier: &[],
};

pub static CURSOR_THEME: Key = Key {
    path: "cursor.theme",
    kind: Kind::Text,
    fallback: Fallback::Text("breeze_cursors"),
    description: "The cursor theme, by its folder name under /usr/share/icons.",
    earlier: &[],
};
pub static CURSOR_SIZE: Key = Key {
    path: "cursor.size",
    kind: Kind::Int { min: 8, max: 128 },
    fallback: Fallback::Int(24),
    description: "The cursor's size in pixels.",
    earlier: &[],
};

pub static WALLPAPER_MOOD: Key = Key {
    path: "wallpaper.mood",
    kind: Kind::OneOf(&["automatic", "dawn", "dusk", "night"]),
    fallback: Fallback::Text("automatic"),
    description: "Which of the desk's wallpapers to show: \"automatic\" follows the time of day.",
    earlier: &[],
};
pub static WALLPAPER_FILE: Key = Key {
    path: "wallpaper.file",
    kind: Kind::Path,
    fallback: Fallback::Text(""),
    description: "A picture of your own to show instead (empty: the desk's wallpapers).",
    earlier: &[],
};

static KEYS: [Key; 14] = [
    STYLE,
    FROST,
    ACCENT,
    ICON_THEME,
    FONT_INTERFACE,
    FONT_DOCUMENT,
    FONT_MONOSPACE,
    TEXT_SCALE,
    HINTING,
    ANTIALIASING,
    CURSOR_THEME,
    CURSOR_SIZE,
    WALLPAPER_MOOD,
    WALLPAPER_FILE,
];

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

/// Whether the style follows the sun (`style = "auto"`).
pub fn follows_sun(config: &Config) -> bool {
    config.text(&STYLE) == "auto"
}

/// The accent's name in a configuration of this area.
pub fn accent(config: &Config) -> String {
    config.text(&ACCENT)
}

/// Whether the taskbar and panels are frosted.
pub fn frost(config: &Config) -> bool {
    config.bool(&FROST)
}
