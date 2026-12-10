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

    /// Looks a colour up by its token name (`"paper"`, `"accent-soft"`, ...).
    /// Panics on unknown names: that is a typo in the shell, not a runtime condition.
    pub fn get(&self, name: &str) -> Rgba {
        *self
            .0
            .get(name)
            .unwrap_or_else(|| panic!("unknown colour token `{name}`"))
    }
}

#[derive(Debug, Clone)]
pub struct Tokens {
    pub light: Palette,
    /// The dark palette used until the user chooses another (`color.dark.default`).
    pub dark: Palette,
    /// Every dark palette the user can choose, by name (`"charcoal"`, `"graphite"`, ...).
    dark_palettes: HashMap<String, Palette>,
    dark_default: String,
    radius: HashMap<String, f32>,
    type_scale: HashMap<String, f32>,
    shell: HashMap<String, f32>,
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
        // `color.dark` holds several complete palettes and names the default one.
        let dark = root
            .pointer("/color/dark")
            .and_then(Value::as_object)
            .ok_or("missing color.dark")?;
        let dark_default = dark
            .get("default")
            .and_then(Value::as_str)
            .ok_or("color.dark.default is not a string")?
            .to_owned();
        let dark_palettes = dark
            .iter()
            .filter(|(_, v)| v.is_object())
            .map(|(name, v)| Ok((name.clone(), palette(v, &format!("dark.{name}"))?)))
            .collect::<Result<HashMap<_, _>, String>>()?;
        let default_palette = dark_palettes.get(&dark_default).cloned().ok_or(format!(
            "color.dark.default names `{dark_default}`, which is not a palette"
        ))?;
        Ok(Self {
            light: palette(
                root.pointer("/color/light").unwrap_or(&Value::Null),
                "light",
            )?,
            dark: default_palette,
            dark_palettes,
            dark_default,
            radius: numbers(&root["radius"], "radius")?,
            type_scale: numbers(&root["type"]["scale"], "type.scale")?,
            shell: numbers(&root["shell"], "shell")?,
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

    /// A dark palette by name, if the tokens define it.
    pub fn dark_palette(&self, name: &str) -> Option<&Palette> {
        self.dark_palettes.get(name)
    }

    /// The names of the dark palettes, sorted, and the name of the default one.
    pub fn dark_palette_names(&self) -> (Vec<&str>, &str) {
        let mut names: Vec<&str> = self.dark_palettes.keys().map(String::as_str).collect();
        names.sort_unstable();
        (names, &self.dark_default)
    }

    pub fn radius(&self, name: &str) -> f32 {
        self.radius[name]
    }

    /// Font size in logical pixels from the type scale (`"caption"`, `"body"`, ...).
    pub fn type_size(&self, name: &str) -> f32 {
        self.type_scale[name]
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
    fn four_dark_palettes_and_charcoal_is_the_default() {
        let t = Tokens::load().unwrap();
        let (names, default) = t.dark_palette_names();
        assert_eq!(names, ["blue-black", "charcoal", "graphite", "true-dark"]);
        assert_eq!(default, "charcoal");
        assert_eq!(t.dark.get("paper"), Rgba::from_hex("#201E1C").unwrap());
        // Every dark palette defines every colour the light one does.
        for name in names {
            let dark = t.dark_palette(name).unwrap();
            for key in t.light.0.keys() {
                assert!(dark.0.contains_key(key), "color.dark.{name} lacks `{key}`");
            }
        }
    }
}
