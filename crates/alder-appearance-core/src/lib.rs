//! The appearance decision. Core tier, sans-IO.
//!
//! The user chooses a style (light or dark) and an accent, in `~/.config/alder/appearance.toml`
//! (dark is warm charcoal, the only dark theme). [`decide`] takes the effective configuration
//! and says, as a plain value, everything that follows: the generated colour files, the GNOME interface settings,
//! the KDE colour scheme and what the Settings portal reports. The appearance service
//! (`alder-appearance`) carries the [`Plan`] out and nothing else writes those files, so a change
//! reaches the shell, libadwaita and GTK 3 apps, the window decorations and the portal in one step
//! (theming RFC, claim T4).

pub mod derived;
pub mod devices;
pub mod kdeglobals;

pub use derived::{Inputs, KdeFile, KeyWrite, derived, set_keys};

use alder_theme_bridges::{
    Choice, Mode, Tokens, colour_scheme, gtk3_css, gtk4_css, palette, scheme_name,
};

/// Light or dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    Light,
    Dark,
}

impl Style {
    pub fn as_str(self) -> &'static str {
        match self {
            Style::Light => "light",
            Style::Dark => "dark",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "light" => Some(Style::Light),
            "dark" => Some(Style::Dark),
            _ => None,
        }
    }
    pub fn mode(self) -> Mode {
        match self {
            Style::Light => Mode::Light,
            Style::Dark => Mode::Dark,
        }
    }
}

/// What the user chose. Light is the default (owner decision); the accent is the tokens' own
/// (copper) until chosen.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Preference {
    pub style: Style,
    pub accent: String,
}

impl Preference {
    pub fn defaults(tokens: &Tokens) -> Self {
        let c = Choice::defaults(tokens);
        Self {
            style: Style::Light,
            accent: c.accent,
        }
    }

    /// Whether the tokens define the accent.
    pub fn is_valid(&self, tokens: &Tokens) -> bool {
        self.choice().is_known(tokens)
    }

    pub fn choice(&self) -> Choice {
        Choice {
            accent: self.accent.clone(),
        }
    }

    /// The choice in a configuration of the `appearance` area (`alder_config::areas::appearance`).
    /// An accent the tokens do not define is the default accent: the file's other keys still
    /// apply.
    pub fn from_config(config: &alder_config::Config, tokens: &Tokens) -> Self {
        Self::from_config_at(config, tokens, false)
    }

    /// The same, with the sun's answer: `style = "auto"` is dark while `night` is true (the edge
    /// knows the clock and the place; this stays a function of its arguments).
    pub fn from_config_at(config: &alder_config::Config, tokens: &Tokens, night: bool) -> Self {
        use alder_config::areas::appearance;
        let mut p = Self::defaults(tokens);
        let dark = if appearance::follows_sun(config) {
            night
        } else {
            appearance::style(config) == alder_config::areas::appearance::Style::Dark
        };
        if dark {
            p.style = Style::Dark;
        }
        let accent = appearance::accent(config);
        if tokens.accent(&accent).is_some() {
            p.accent = accent;
        }
        p
    }
}

/// What the old state file (`~/.local/state/alder/appearance`, `style=` and `accent=` lines)
/// said: read once to carry a choice over to `appearance.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Carryover {
    pub style: Option<Style>,
    pub accent: Option<String>,
}

impl Carryover {
    /// Lenient: unknown keys and values are ignored, so a damaged file carries over what it can.
    pub fn parse(text: &str, tokens: &Tokens) -> Self {
        let mut out = Self::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim();
            match k.trim() {
                "style" => out.style = Style::parse(v).or(out.style),
                "accent" if tokens.accent(v).is_some() => out.accent = Some(v.to_owned()),
                _ => {}
            }
        }
        out
    }

    /// Whether the file said anything worth carrying.
    pub fn is_empty(&self) -> bool {
        self.style.is_none() && self.accent.is_none()
    }

    /// `pref` with what the old file said where `appearance.toml` said nothing (`style_set` and
    /// `accent_set` say which keys the file gave).
    pub fn onto(&self, pref: &Preference, style_set: bool, accent_set: bool) -> Preference {
        let mut p = pref.clone();
        if !style_set && let Some(s) = self.style {
            p.style = s;
        }
        if !accent_set && let Some(a) = &self.accent {
            p.accent = a.clone();
        }
        p
    }
}

/// Where a generated file lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Root {
    /// `$XDG_CONFIG_HOME`.
    Config,
    /// `$XDG_DATA_HOME`.
    Data,
}

/// A file the service writes, whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub root: Root,
    pub path: &'static str,
    pub text: String,
}

/// A GSettings key to set, as the text `gsettings set` takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub schema: &'static str,
    pub key: &'static str,
    pub value: String,
}

/// What the Settings portal reports under `org.freedesktop.appearance`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortalValues {
    /// 0 no preference, 1 dark, 2 light.
    pub color_scheme: u32,
    /// sRGB, each 0 to 1.
    pub accent: (f64, f64, f64),
    /// 0 no preference, 1 more.
    pub contrast: u32,
}

/// The Settings portal's namespace for the look of the desk.
pub const APPEARANCE_NAMESPACE: &str = "org.freedesktop.appearance";

/// One value in the portal's appearance namespace.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PortalValue {
    /// A `u`.
    Number(u32),
    /// A `(ddd)`, sRGB.
    Rgb(f64, f64, f64),
}

impl PortalValues {
    /// The keys of `org.freedesktop.appearance` and their values. Reduced motion is not a choice
    /// Alder offers, so it is reported as no preference.
    pub fn entries(&self) -> [(&'static str, PortalValue); 4] {
        [
            ("color-scheme", PortalValue::Number(self.color_scheme)),
            (
                "accent-color",
                PortalValue::Rgb(self.accent.0, self.accent.1, self.accent.2),
            ),
            ("contrast", PortalValue::Number(self.contrast)),
            ("reduced-motion", PortalValue::Number(0)),
        ]
    }

    /// One key's value, or `None` for a key the namespace does not have.
    pub fn get(&self, key: &str) -> Option<PortalValue> {
        self.entries()
            .into_iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v)
    }
}

/// Whether the portal's namespace filter (`ReadAll`'s argument) asks for `namespace`. An empty
/// filter or `*` asks for everything; a pattern ending in `*` asks for a prefix; any other is
/// exact.
pub fn namespace_matches(filters: &[String], namespace: &str) -> bool {
    filters.is_empty()
        || filters.iter().any(|f| match f.strip_suffix('*') {
            Some(prefix) => namespace.starts_with(prefix),
            None => f == namespace,
        })
}

/// Everything that follows from a preference.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub files: Vec<File>,
    pub settings: Vec<Setting>,
    /// The KDE colour scheme to make current: its file's base name, as `kdeglobals` names it.
    pub kde_scheme: String,
    pub portal: PortalValues,
    /// Named keys to set in KDE's shared files (fonts, icons, cursor, windows, keyboard).
    pub keys: Vec<KeyWrite>,
}

/// GNOME's nine named accents with libadwaita's colours: the portal's accent is snapped to one of
/// these by libadwaita, so the GSettings key carries the nearest.
const GNOME_ACCENTS: [(&str, (u8, u8, u8)); 9] = [
    ("blue", (0x35, 0x84, 0xe4)),
    ("teal", (0x21, 0x90, 0xa4)),
    ("green", (0x3a, 0x94, 0x4a)),
    ("yellow", (0xc8, 0x88, 0x00)),
    ("orange", (0xed, 0x5b, 0x00)),
    ("red", (0xe6, 0x2d, 0x42)),
    ("pink", (0xd5, 0x61, 0x99)),
    ("purple", (0x91, 0x41, 0xac)),
    ("slate", (0x6f, 0x83, 0x96)),
];

/// Hue in degrees and saturation, both of an sRGB triple.
fn hue_saturation(c: (u8, u8, u8)) -> (f64, f64) {
    let top = c.0.max(c.1).max(c.2);
    if top == c.0.min(c.1).min(c.2) {
        return (0.0, 0.0);
    }
    let (r, g, b) = (unit(c.0), unit(c.1), unit(c.2));
    let max = unit(top);
    let d = max - r.min(g).min(b);
    let h = if top == c.0 {
        ((g - b) / d).rem_euclid(6.0)
    } else if top == c.1 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, d / max)
}

/// The nearest of GNOME's named accents: by hue, and slate for a colour with little saturation.
/// (By RGB distance copper would land on yellow, though it reads as orange.)
fn nearest_gnome_accent(rgb: (u8, u8, u8)) -> &'static str {
    let (h, s) = hue_saturation(rgb);
    if s < 0.25 {
        return "slate";
    }
    let gap = |a: f64, b: f64| {
        let d = (a - b).abs();
        d.min(360.0 - d)
    };
    GNOME_ACCENTS
        .iter()
        .filter(|(name, _)| *name != "slate")
        .min_by(|(_, x), (_, y)| {
            gap(h, hue_saturation(*x).0).total_cmp(&gap(h, hue_saturation(*y).0))
        })
        .map_or("blue", |(name, _)| name)
}

fn unit(v: u8) -> f64 {
    f64::from(v) / 255.0
}

/// Decide, from the effective `appearance` configuration. Total: an accent the tokens do not
/// define is the default one (see [`Preference::from_config`]).
pub fn decide(tokens: &Tokens, config: &alder_config::Config) -> Option<Plan> {
    plan(tokens, &Preference::from_config(config, tokens))
}

/// What follows from a choice. `None` for an accent the tokens do not define.
pub fn plan(tokens: &Tokens, pref: &Preference) -> Option<Plan> {
    let choice = pref.choice();
    let mode = pref.style.mode();
    let accent = palette(tokens, mode, &choice)?.get("accent");
    let dark = pref.style == Style::Dark;
    let scheme_file: &'static str = match mode {
        Mode::Light => "color-schemes/AlderLight.colors",
        Mode::Dark => "color-schemes/AlderDark.colors",
    };
    let files = vec![
        // Light and dark both live in this file, under `prefers-color-scheme`, so a style change
        // does not rewrite it; an accent change does.
        File {
            root: Root::Config,
            path: "gtk-4.0/gtk.css",
            text: gtk4_css(tokens, &choice)?,
        },
        // GTK 3 has no media queries: this one is the active mode's.
        File {
            root: Root::Config,
            path: "gtk-3.0/gtk.css",
            text: gtk3_css(tokens, &choice, mode)?,
        },
        File {
            root: Root::Data,
            path: scheme_file,
            text: colour_scheme(tokens, &choice, mode)?,
        },
    ];
    let settings = vec![
        Setting {
            schema: "org.gnome.desktop.interface",
            key: "color-scheme",
            value: if dark { "prefer-dark" } else { "prefer-light" }.to_owned(),
        },
        Setting {
            schema: "org.gnome.desktop.interface",
            key: "gtk-theme",
            value: if dark { "adw-gtk3-dark" } else { "adw-gtk3" }.to_owned(),
        },
        Setting {
            schema: "org.gnome.desktop.interface",
            key: "accent-color",
            value: nearest_gnome_accent((accent.r, accent.g, accent.b)).to_owned(),
        },
    ];
    let kde_scheme = scheme_file
        .trim_start_matches("color-schemes/")
        .trim_end_matches(".colors")
        .to_owned();
    debug_assert!(scheme_name(mode).replace(' ', "") == kde_scheme);
    Some(Plan {
        files,
        settings,
        kde_scheme,
        portal: PortalValues {
            color_scheme: if dark { 1 } else { 2 },
            accent: (unit(accent.r), unit(accent.g), unit(accent.b)),
            contrast: 0,
        },
        keys: Vec::new(),
    })
}

/// Everything that follows from the settings: [`plan`] for the colours, and the fonts, icon
/// theme, cursor, window behaviour and keyboard in the formats KDE, KWin and GTK read. A function
/// of the three areas' configurations and the tokens, and of nothing on disk (claim CF6).
pub fn decide_all(tokens: &Tokens, inputs: &Inputs<'_>) -> Option<Plan> {
    use alder_config::areas::appearance as a;
    let pref = Preference::from_config(inputs.appearance, tokens);
    let mut p = plan(tokens, &pref)?;
    let dark = pref.style == Style::Dark;
    for dir in ["gtk-4.0", "gtk-3.0"] {
        p.files.push(File {
            root: Root::Config,
            path: if dir == "gtk-4.0" {
                "gtk-4.0/settings.ini"
            } else {
                "gtk-3.0/settings.ini"
            },
            text: derived::gtk_settings_ini(inputs, dark),
        });
    }
    let cfg = inputs.appearance;
    let font = |k: &alder_config::Key| {
        let (family, size) = derived::split_font(&cfg.text(k));
        format!("{family} {size}")
    };
    let gnome = |key: &'static str, value: String| Setting {
        schema: "org.gnome.desktop.interface",
        key,
        value,
    };
    p.settings.extend([
        gnome("font-name", font(&a::FONT_INTERFACE)),
        gnome("document-font-name", font(&a::FONT_DOCUMENT)),
        gnome("monospace-font-name", font(&a::FONT_MONOSPACE)),
        gnome(
            "text-scaling-factor",
            format!("{}", cfg.num(&a::TEXT_SCALE)),
        ),
        gnome("font-antialiasing", cfg.text(&a::ANTIALIASING)),
        gnome("font-hinting", cfg.text(&a::HINTING)),
        gnome("icon-theme", cfg.text(&a::ICON_THEME)),
        gnome("cursor-theme", cfg.text(&a::CURSOR_THEME)),
        gnome("cursor-size", cfg.int(&a::CURSOR_SIZE).to_string()),
        // GTK and libadwaita apps on Wayland read the title-bar buttons from here, ahead of
        // `gtk-decoration-layout` in `settings.ini` (the end-to-end run).
        Setting {
            schema: "org.gnome.desktop.wm.preferences",
            key: "button-layout",
            value: derived::decoration_layout(inputs.desk),
        },
    ]);
    p.keys = derived::key_writes(inputs);
    Some(p)
}

#[cfg(test)]
mod tests;
