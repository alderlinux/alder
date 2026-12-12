//! Alder design tokens, read from the shared `design/tokens.json` (the same file
//! that generates the CSS variables for the HTML mockups). Nothing here depends on a
//! UI toolkit; consumers convert [`Rgba`] to their own colour type.

use serde_json::Value;
use std::collections::HashMap;

const TOKENS_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../design/tokens.json"
));

/// sRGB colour with straight (non-premultiplied) 8-bit alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    /// Parses `#RRGGBB` or `#RRGGBBAA`.
    pub fn from_hex(hex: &str) -> Option<Self> {
        let digits = hex.strip_prefix('#')?;
        if !matches!(digits.len(), 6 | 8) || !digits.is_ascii() {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
        Some(Self {
            r: byte(0)?,
            g: byte(2)?,
            b: byte(4)?,
            a: if digits.len() == 8 { byte(6)? } else { 255 },
        })
    }

    /// The same colour with its alpha multiplied by `factor` (0..=1).
    pub fn faded(self, factor: f32) -> Self {
        Self {
            a: (f32::from(self.a) * factor.clamp(0.0, 1.0)).round() as u8,
            ..self
        }
    }
}

#[derive(Debug, Clone)]
pub struct Palette(HashMap<String, Rgba>);

impl Palette {
    /// The token names in this palette, in no particular order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// A colour by token name, if the palette has it.
    pub fn try_get(&self, name: &str) -> Option<Rgba> {
        self.0.get(name).copied()
    }

    /// This palette with `name` set to `colour`.
    #[must_use]
    pub fn with(mut self, name: &str, colour: Rgba) -> Self {
        self.0.insert(name.to_owned(), colour);
        self
    }

    /// This palette with every colour `over` defines replacing its own.
    #[must_use]
    pub fn overlaid(mut self, over: &Palette) -> Self {
        self.0.extend(over.0.iter().map(|(k, v)| (k.clone(), *v)));
        self
    }

    /// Looks a colour up by its token name (`"paper"`, `"accent-soft"`, ...).
    /// Panics on unknown names: that is a typo in the shell, not a runtime condition.
    pub fn get(&self, name: &str) -> Rgba {
        *self
            .0
            .get(name)
            .unwrap_or_else(|| panic!("unknown colour token `{name}`"))
    }
}

/// A named group of colours that has one appearance per mode: `color.chart`, `color.syntax` or
/// `color.terminal`.
#[derive(Debug, Clone)]
pub struct Scheme {
    /// Names in the order the tokens list them (for the chart: the order series are assigned in).
    order: Vec<String>,
    light: Palette,
    dark: Palette,
}

impl Scheme {
    /// The colours for one appearance.
    pub fn palette(&self, dark: bool) -> &Palette {
        if dark { &self.dark } else { &self.light }
    }

    /// The colour called `name` in one appearance, if the group has it.
    pub fn colour(&self, name: &str, dark: bool) -> Option<Rgba> {
        self.palette(dark).0.get(name).copied()
    }

    /// The names, in the tokens' order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.order.iter().map(String::as_str)
    }

    /// The colours of one appearance in the tokens' order, with their names.
    pub fn in_order(&self, dark: bool) -> impl Iterator<Item = (&str, Rgba)> {
        let palette = self.palette(dark);
        self.order
            .iter()
            .filter_map(|name| Some((name.as_str(), *palette.0.get(name)?)))
    }
}

#[derive(Debug, Clone)]
pub struct Tokens {
    /// `color.chart`: the series palette, in assignment order (processor, memory, graphics,
    /// network, storage).
    pub chart: Scheme,
    /// `color.syntax`: the Editor's colours for code.
    pub syntax: Scheme,
    /// `color.terminal`: the Terminal's own colours.
    pub terminal: Scheme,
    pub light: Palette,
    /// `color.light-contrast`: the colours that change in light when the user asks for more
    /// contrast. Only the names it lists differ from [`Tokens::light`].
    pub light_contrast: Palette,
    /// `color.accent`: each accent as its `[light, dark]` pair, by name.
    accents: HashMap<String, (Rgba, Rgba)>,
    accent_default: String,
    /// `color.dark`: the one dark theme, warm charcoal.
    pub dark: Palette,
    radius: HashMap<String, f32>,
    type_scale: HashMap<String, f32>,
    shell: HashMap<String, f32>,
    app: HashMap<String, f32>,
    motion: HashMap<String, String>,
    /// `color.grove`: one dye per grove, by name (`"ochre"`, `"fen"`, ...). The same in both schemes.
    pub grove: Palette,
    space: HashMap<String, f32>,
    fonts: HashMap<String, String>,
}

impl Tokens {
    /// Parses the tokens file that was embedded at compile time.
    pub fn load() -> Result<Self, String> {
        Self::parse(TOKENS_JSON)
    }

    pub fn parse(json: &str) -> Result<Self, String> {
        let root: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let palette = |value: &Value, mode: &str| -> Result<Palette, String> {
            let object = value.as_object().ok_or(format!("missing color.{mode}"))?;
            object
                .iter()
                .filter(|(name, _)| !name.starts_with('$'))
                .map(|(name, v)| {
                    let hex = v
                        .as_str()
                        .ok_or(format!("color.{mode}.{name} is not a string"))?;
                    let rgba = Rgba::from_hex(hex)
                        .ok_or(format!("color.{mode}.{name}: bad hex `{hex}`"))?;
                    Ok((name.clone(), rgba))
                })
                .collect::<Result<_, String>>()
                .map(Palette)
        };
        let numbers = |value: &Value, what: &str| -> Result<HashMap<String, f32>, String> {
            value
                .as_object()
                .ok_or(format!("missing {what}"))?
                .iter()
                .map(|(k, v)| {
                    Ok((
                        k.clone(),
                        v.as_f64().ok_or(format!("{what}.{k} is not a number"))? as f32,
                    ))
                })
                .collect()
        };
        let scheme = |group: &str| -> Result<Scheme, String> {
            let node = root
                .pointer(&format!("/color/{group}"))
                .ok_or(format!("missing color.{group}"))?;
            let light = palette(&node["light"], &format!("{group}.light"))?;
            let dark = palette(&node["dark"], &format!("{group}.dark"))?;
            // The tokens list the order explicitly (JSON objects are unordered here); a group
            // without an `order` is ordered by name.
            let order: Vec<String> = match node.get("order") {
                Some(list) => list
                    .as_array()
                    .ok_or(format!("color.{group}.order is not a list"))?
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .map(str::to_owned)
                            .ok_or(format!("color.{group}.order holds a non-string"))
                    })
                    .collect::<Result<_, String>>()?,
                None => {
                    let mut names: Vec<String> = light.0.keys().cloned().collect();
                    names.sort_unstable();
                    names
                }
            };
            let mut sorted = order.clone();
            sorted.sort_unstable();
            let mut have: Vec<String> = light.0.keys().cloned().collect();
            have.sort_unstable();
            let mut have_dark: Vec<String> = dark.0.keys().cloned().collect();
            have_dark.sort_unstable();
            if sorted != have || sorted != have_dark {
                return Err(format!(
                    "color.{group}: light, dark and order do not name the same colours"
                ));
            }
            Ok(Scheme { order, light, dark })
        };
        let accent_node = root
            .pointer("/color/accent")
            .and_then(Value::as_object)
            .ok_or("missing color.accent")?;
        let accent_default = accent_node
            .get("default")
            .and_then(Value::as_str)
            .ok_or("color.accent.default is not a string")?
            .to_owned();
        let accents = accent_node
            .iter()
            .filter_map(|(name, v)| v.as_array().map(|pair| (name, pair)))
            .map(|(name, pair)| {
                let hex = |i: usize| {
                    pair.get(i)
                        .and_then(Value::as_str)
                        .and_then(Rgba::from_hex)
                        .ok_or(format!("color.accent.{name}[{i}] is not a colour"))
                };
                Ok((name.clone(), (hex(0)?, hex(1)?)))
            })
            .collect::<Result<HashMap<_, _>, String>>()?;
        if !accents.contains_key(&accent_default) {
            return Err(format!(
                "color.accent.default names `{accent_default}`, which is not an accent"
            ));
        }
        Ok(Self {
            chart: scheme("chart")?,
            syntax: scheme("syntax")?,
            terminal: scheme("terminal")?,
            light: palette(
                root.pointer("/color/light").unwrap_or(&Value::Null),
                "light",
            )?,
            light_contrast: palette(
                root.pointer("/color/light-contrast")
                    .unwrap_or(&Value::Null),
                "light-contrast",
            )?,
            accents,
            accent_default,
            dark: palette(root.pointer("/color/dark").unwrap_or(&Value::Null), "dark")?,
            radius: numbers(&root["radius"], "radius")?,
            type_scale: numbers(&root["type"]["scale"], "type.scale")?,
            shell: numbers(&root["shell"], "shell")?,
            app: numbers(root.get("app").unwrap_or(&Value::Null), "app")?,
            motion: root
                .get("motion")
                .and_then(Value::as_object)
                .map(|o| {
                    o.iter()
                        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                        .collect()
                })
                .unwrap_or_default(),
            grove: palette(
                root.pointer("/color/grove").unwrap_or(&Value::Null),
                "grove",
            )?,
            space: numbers(root.get("space").unwrap_or(&Value::Null), "space")?,
            fonts: root
                .pointer("/type")
                .and_then(Value::as_object)
                .map(|o| {
                    o.iter()
                        .filter(|(k, _)| !k.starts_with('$'))
                        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                        .collect()
                })
                .unwrap_or_default(),
        })
    }

    /// An accent's `[light, dark]` colours by name (`"copper"`, `"ochre"`, ...).
    pub fn accent(&self, name: &str) -> Option<(Rgba, Rgba)> {
        self.accents.get(name).copied()
    }

    /// The names of the accents, sorted, and the name of the default one.
    pub fn accent_names(&self) -> (Vec<&str>, &str) {
        let mut names: Vec<&str> = self.accents.keys().map(String::as_str).collect();
        names.sort_unstable();
        (names, &self.accent_default)
    }

    pub fn radius(&self, name: &str) -> f32 {
        self.radius[name]
    }

    /// Font size in logical pixels from the type scale (`"caption"`, `"body"`, ...).
    pub fn type_size(&self, name: &str) -> f32 {
        self.type_scale[name]
    }

    /// A metric of an app window's frame, in logical pixels, from `design/mockups/src/base.css`
    /// (`.side`, `.row`, `.head`, `.tool`, `.wc`, `.pathbar`): `"sidebar-width"`, `"row-height"`,
    /// ... `None` for a name the `app` tokens do not have.
    pub fn app(&self, name: &str) -> Option<f32> {
        self.app.get(name).copied()
    }

    /// A duration from `motion` (`"fast"`, `"base"`, `"slow"`, `"toast-life"`), parsed from its
    /// `120ms` or `6s` spelling. `None` for a name that is not a duration.
    pub fn duration(&self, name: &str) -> Option<std::time::Duration> {
        let text = self.motion.get(name)?;
        if let Some(ms) = text.strip_suffix("ms") {
            return ms.parse().ok().map(std::time::Duration::from_millis);
        }
        let secs: u64 = text.strip_suffix('s')?.parse().ok()?;
        Some(std::time::Duration::from_secs(secs))
    }

    pub fn shell(&self, name: &str) -> f32 {
        self.shell[name]
    }

    /// A spacing step in logical pixels (`"1"` is 4, `"2"` is 8, ...).
    pub fn space(&self, name: &str) -> Option<f32> {
        self.space.get(name).copied()
    }

    /// A font family by role: `"ui"`, `"brand"` or `"mono"`.
    pub fn font(&self, role: &str) -> Option<&str> {
        self.fonts.get(role).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_with_and_without_alpha() {
        assert_eq!(
            Rgba::from_hex("#B85C2A"),
            Some(Rgba {
                r: 0xB8,
                g: 0x5C,
                b: 0x2A,
                a: 255
            })
        );
        assert_eq!(Rgba::from_hex("#FAF7F0B8").map(|c| c.a), Some(0xB8));
        assert_eq!(Rgba::from_hex("B85C2A"), None);
        assert_eq!(Rgba::from_hex("#B85C2"), None);
    }

    #[test]
    fn the_shipped_tokens_parse() {
        let t = Tokens::load().unwrap();
        assert_eq!(t.light.get("accent"), Rgba::from_hex("#B85C2A").unwrap());
        assert_eq!(t.radius("panel"), 16.0);
        assert_eq!(t.shell("bar-height"), 52.0);
        assert_eq!(t.app("sidebar-width"), Some(212.0));
        assert_eq!(
            t.duration("fast"),
            Some(std::time::Duration::from_millis(120))
        );
        assert_eq!(
            t.duration("toast-life"),
            Some(std::time::Duration::from_secs(6))
        );
        assert_eq!(t.duration("ease"), None);
        assert_eq!(t.app("row-height"), Some(32.0));
        assert_eq!(t.type_size("body"), 13.0);
    }

    #[test]
    fn spacing_and_font_families() {
        let t = Tokens::load().unwrap();
        assert_eq!(t.space("2"), Some(8.0));
        assert_eq!(t.font("ui"), Some("Inter"));
        assert_eq!(t.font("nope"), None);
        assert!(t.light.names().any(|n| n == "frost-bar"));
    }

    #[test]
    fn one_dark_theme_and_it_is_warm_charcoal() {
        let t = Tokens::load().unwrap();
        assert_eq!(t.dark.get("paper"), Rgba::from_hex("#201E1C").unwrap());
        // The dark theme defines every colour the light one does.
        for key in t.light.0.keys() {
            assert!(t.dark.0.contains_key(key), "color.dark lacks `{key}`");
        }
    }

    #[test]
    fn chart_is_an_ordered_series_palette_without_copper() {
        let t = Tokens::load().unwrap();
        let series: Vec<&str> = t.chart.names().collect();
        assert_eq!(
            series,
            ["processor", "memory", "graphics", "network", "storage"]
        );
        let copper = t.light.get("accent");
        let copper_dark = t.dark.get("accent");
        for (name, colour) in t.chart.in_order(false) {
            assert_ne!(colour, copper, "chart series `{name}` is copper");
        }
        for (name, colour) in t.chart.in_order(true) {
            assert_ne!(colour, copper_dark, "chart series `{name}` is copper");
        }
        assert_eq!(
            t.chart.colour("processor", false),
            Rgba::from_hex("#3E7D5A")
        );
        assert_eq!(t.chart.colour("processor", true), Rgba::from_hex("#6DB58C"));
        assert_eq!(t.chart.colour("copper", false), None);
    }

    #[test]
    fn syntax_and_terminal_hold_the_mockups_values() {
        let t = Tokens::load().unwrap();
        assert_eq!(t.syntax.colour("keyword", false), Rgba::from_hex("#57448A"));
        assert_eq!(t.syntax.colour("comment", true), Rgba::from_hex("#7E786F"));
        assert_eq!(t.terminal.colour("blue", false), Rgba::from_hex("#3B6E8F"));
        // The generated theme's dark values (#455): ground = paper-sunken, foreground = ink, green = ok-text.
        assert_eq!(
            t.terminal.colour("background", true),
            Rgba::from_hex("#181715")
        );
        assert_eq!(
            t.terminal.colour("foreground", true),
            Rgba::from_hex("#EFEBE3")
        );
        assert_eq!(t.terminal.colour("green", true), Rgba::from_hex("#8CCBA6"));
        assert_eq!(t.terminal.colour("cyan", true), Rgba::from_hex("#7FC1C9"));
        assert_eq!(
            t.terminal.colour("selection", true).map(|c| c.a),
            Some(0x33)
        );
    }

    #[test]
    fn a_group_with_mismatched_modes_is_rejected() {
        let json = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../design/tokens.json"
        ))
        .replace("\"storage\": \"#9AA7B2\"", "\"disk\": \"#9AA7B2\"");
        let err = Tokens::parse(&json).unwrap_err();
        assert!(err.contains("color.chart"), "{err}");
    }

    /// A group under `color` that no code reads is a token nobody can use. Every group is either
    /// read by `Tokens` or named here as not read yet; adding a group to the tokens fails this
    /// test until one or the other is true.
    #[test]
    fn every_colour_group_is_read_or_listed_as_unread() {
        const READ: &[&str] = &["light", "dark", "chart", "syntax", "terminal", "grove"];
        const NOT_READ_YET: &[&str] = &["light-contrast", "accent"];
        let root: Value = serde_json::from_str(TOKENS_JSON).unwrap();
        let groups = root["color"].as_object().unwrap();
        for name in groups.keys().filter(|k| !k.starts_with('$')) {
            assert!(
                READ.contains(&name.as_str()) || NOT_READ_YET.contains(&name.as_str()),
                "color.{name} is neither read by Tokens nor listed as unread"
            );
        }
        for name in READ.iter().chain(NOT_READ_YET) {
            assert!(
                groups.contains_key(*name),
                "color.{name} is listed but gone"
            );
        }
        for name in NOT_READ_YET {
            assert!(!READ.contains(name));
        }
    }
}
