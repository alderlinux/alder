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

/// What VTE (or any terminal) needs for one appearance: ground, text, selection, cursor and the
/// sixteen indexed colours in ANSI order. Every value is a `color.terminal` token; nothing here
/// is computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalColours {
    pub background: Rgba,
    pub foreground: Rgba,
    /// Has alpha: the selection is drawn over the text.
    pub selection: Rgba,
    pub cursor: Rgba,
    /// Indexes 0 to 15: black, red, green, yellow, blue, magenta, cyan, grey (white), then
    /// bright black (`dim`), bright red .. bright cyan, bright white.
    pub ansi: [Rgba; 16],
}

/// Logical-pixel width threshold below which an app window switches to its single-page narrow
/// layout (`app.narrow-breakpoint`, 640 logical pixels in `15t-files-narrow`, #996).
///
/// The threshold is strictly exclusive (`width < threshold`): 639 logical pixels is narrow,
/// while 640 and 641 logical pixels remain wide. Because layout coordinates are logical pixels,
/// the transition happens at the same logical width at every display scale factor (`1x`, `2x`,
/// `3x`, ...).
///
/// # Using this threshold with libadwaita in Files (#830)
///
/// `alder-ui` stays GTK-only and does **not** wrap `AdwBreakpoint` or `AdwNavigationView`
/// (resolving the stale assumption in #830). Instead, Files owns its `adw::ApplicationWindow`
/// frame and creates an `adw::Breakpoint` directly from this token:
///
/// - Pass [`NarrowBreakpoint::max_width_px`] (`639`) to libadwaita's inclusive
///   `AdwBreakpointCondition::new_length(LengthType::MaxWidth, f64::from(bp.max_width_px()), LengthUnit::Px)`
///   so the breakpoint applies strictly below 640 logical pixels (`<= 639`, i.e. `< 640`),
///   matching GTK's device-scale-independent logical pixels.
/// - Host the existing GTK-only `alder-ui` kit children (sidebar, header bar, path bar, list,
///   footer) inside Files' own wide split or `adw::NavigationView` pages without adding
///   libadwaita wrappers to `alder-ui`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NarrowBreakpoint(u32);

impl NarrowBreakpoint {
    /// The exclusive threshold in logical pixels (`640`).
    pub const fn logical_px(self) -> u32 {
        self.0
    }

    /// The inclusive `max-width` in logical pixels (`639`) for `AdwBreakpointCondition`
    /// (`max-width: 639px` matches widths strictly below `640`).
    pub const fn max_width_px(self) -> u32 {
        self.0.saturating_sub(1)
    }

    /// Whether a window of `logical_width` logical pixels is in the narrow layout (`< threshold`).
    pub const fn is_narrow(self, logical_width: u32) -> bool {
        logical_width < self.0
    }

    /// Whether a window of `physical_width` device pixels at `scale_factor` (`1`, `2`, ...)
    /// is strictly below the logical-pixel threshold, independent of display scale.
    pub const fn is_narrow_at_scale(self, physical_width: u32, scale_factor: u32) -> bool {
        let scale = if scale_factor == 0 { 1 } else { scale_factor };
        (physical_width as u64) < (self.0 as u64) * (scale as u64)
    }
}

/// The `color.terminal` names of the sixteen ANSI colours, in index order.
pub const ANSI_NAMES: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "grey",
    "dim",
    "bright-red",
    "bright-green",
    "bright-yellow",
    "bright-blue",
    "bright-magenta",
    "bright-cyan",
    "bright-white",
];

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
    /// `color.accent.order`: every accent's name, in the order they are offered.
    accent_order: Vec<String>,
    /// `color.dark`: the one dark theme, warm charcoal.
    pub dark: Palette,
    radius: HashMap<String, f32>,
    type_scale: HashMap<String, f32>,
    shell: HashMap<String, f32>,
    app: HashMap<String, f32>,
    motion: HashMap<String, String>,
    /// `color.grove`: one dye per grove in light mode (`"ochre"`, `"fen"`, ...).
    pub grove: Palette,
    /// `color.grove-dark`: dark-mode grove dyes lifted for Warm Charcoal contrast (#1539).
    pub grove_dark: Palette,
    space: HashMap<String, f32>,
    fonts: HashMap<String, String>,
    elevation: HashMap<String, String>,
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
        let accent_order = accent_node
            .get("order")
            .and_then(Value::as_array)
            .ok_or("color.accent.order is not a list")?
            .iter()
            .map(|v| v.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
            .ok_or("color.accent.order holds something that is not a name")?;
        let accents = accent_node
            .iter()
            .filter(|(name, _)| name.as_str() != "order")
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
        let mut listed: Vec<&str> = accent_order.iter().map(String::as_str).collect();
        listed.sort_unstable();
        let mut defined: Vec<&str> = accents.keys().map(String::as_str).collect();
        defined.sort_unstable();
        if listed != defined {
            return Err("color.accent.order does not name every accent exactly once".to_owned());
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
            accent_order,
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
            grove_dark: palette(
                root.pointer("/color/grove-dark").unwrap_or(&Value::Null),
                "grove-dark",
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
            elevation: root
                .get("elevation")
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

    /// Grove dyes for the active appearance (`color.grove` in light, `color.grove-dark` in dark).
    pub fn grove_palette(&self, dark: bool) -> &Palette {
        if dark { &self.grove_dark } else { &self.grove }
    }

    /// Elevation shadow CSS value by role (`"window"`, `"window-active"`, `"panel"`, `"card"`).
    pub fn elevation(&self, name: &str) -> Option<&str> {
        self.elevation.get(name).map(String::as_str)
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

    /// The names of the accents in the order they are offered (`color.accent.order`).
    pub fn accent_order(&self) -> impl Iterator<Item = &str> {
        self.accent_order.iter().map(String::as_str)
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

    /// The narrow-layout breakpoint (`app.narrow-breakpoint`, 640 logical pixels in
    /// `15t-files-narrow`, #996).
    ///
    /// Returns an error if `app.narrow-breakpoint` is missing, non-positive, or not an exact
    /// integer logical-pixel width.
    pub fn narrow_breakpoint(&self) -> Result<NarrowBreakpoint, String> {
        let value = self
            .app("narrow-breakpoint")
            .ok_or_else(|| "missing app.narrow-breakpoint".to_owned())?;
        if !value.is_finite() || value < 1.0 || value.fract() != 0.0 || value > (u32::MAX as f32) {
            return Err(format!(
                "app.narrow-breakpoint must be a positive integer logical-pixel width, got {value}"
            ));
        }
        Ok(NarrowBreakpoint(value as u32))
    }
}

impl Tokens {
    /// The Terminal's colours for one appearance, or the name of the token that is missing.
    pub fn terminal_colours(&self, dark: bool) -> Result<TerminalColours, String> {
        let get = |name: &str| {
            self.terminal
                .colour(name, dark)
                .ok_or_else(|| format!("color.terminal has no `{name}`"))
        };
        let mut ansi = [get("black")?; 16];
        for (slot, name) in ansi.iter_mut().zip(ANSI_NAMES) {
            *slot = get(name)?;
        }
        Ok(TerminalColours {
            background: get("background")?,
            foreground: get("foreground")?,
            selection: get("selection")?,
            cursor: get("cursor")?,
            ansi,
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_accent_order_names_every_accent_once() {
        let t = super::Tokens::load().unwrap();
        let order: Vec<&str> = t.accent_order().collect();
        assert_eq!(order.first(), Some(&t.accent_names().1));
        assert_eq!(order.len(), t.accent_names().0.len());
        for name in order {
            assert!(t.accent(name).is_some(), "{name}");
        }
        let short = super::TOKENS_JSON.replace(r#""clay", "slate"]"#, r#""clay"]"#);
        assert!(super::Tokens::parse(&short).is_err());
    }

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

    fn contrast(a: Rgba, b: Rgba) -> f64 {
        let lum = |c: Rgba| {
            let f = |v: u8| {
                let v = f64::from(v) / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn the_terminal_has_sixteen_ordered_colours_and_a_cursor_in_both_appearances() {
        let t = Tokens::load().unwrap();
        for dark in [false, true] {
            let c = t.terminal_colours(dark).unwrap();
            let named = |n: &str| t.terminal.colour(n, dark).unwrap();
            // The order is the ANSI one.
            assert_eq!(c.ansi[1], named("red"));
            assert_eq!(c.ansi[4], named("blue"));
            assert_eq!(c.ansi[8], named("dim"), "bright black is the dim colour");
            assert_eq!(c.ansi[12], named("bright-blue"));
            assert_eq!(c.ansi[15], named("bright-white"));
            // All sixteen are different, and opaque.
            for (i, a) in c.ansi.iter().enumerate() {
                assert_eq!(a.a, 255, "ansi {i} is opaque");
                for (j, b) in c.ansi.iter().enumerate().skip(i + 1) {
                    assert_ne!(a, b, "ansi {i} and {j} are the same colour ({dark})");
                }
            }
            // Text colours are readable on the ground.
            for i in (1..=6).chain(9..=14) {
                let ratio = contrast(c.ansi[i], c.background);
                assert!(ratio >= 4.5, "ansi {i} is {ratio:.2}:1 (dark={dark})");
            }
            assert!(
                contrast(c.ansi[8], c.background) >= 3.0,
                "dim (dark={dark})"
            );
            assert!(
                contrast(c.cursor, c.background) >= 3.0,
                "cursor (dark={dark})"
            );
            assert!(contrast(c.foreground, c.background) >= 7.0);
            // The pairs programs draw as a bar: black on grey and on bright white.
            assert!(
                contrast(c.ansi[0], c.ansi[7]) >= 4.5,
                "0 on 7 (dark={dark})"
            );
            assert!(
                contrast(c.ansi[0], c.ansi[15]) >= 4.5,
                "0 on 15 (dark={dark})"
            );
            // A bright colour is a different colour from its normal one, not a copy.
            for i in 1..=6 {
                assert_ne!(c.ansi[i], c.ansi[i + 8]);
            }
        }
        // The cursor is the prompt's accent in both.
        for dark in [false, true] {
            let c = t.terminal_colours(dark).unwrap();
            assert_eq!(Some(c.cursor), t.terminal.colour("prompt", dark));
        }
    }

    #[test]
    fn a_missing_terminal_colour_is_named() {
        let json = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../design/tokens.json"
        ))
        .replace("\"cursor\"", "\"caret\"");
        let tokens = Tokens::parse(&json).unwrap();
        let err = tokens.terminal_colours(false).err().unwrap();
        assert!(err.contains("cursor"), "{err}");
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
        const READ: &[&str] = &[
            "light",
            "light-contrast",
            "dark",
            "accent",
            "chart",
            "syntax",
            "terminal",
            "grove",
            "grove-dark",
        ];
        const NOT_READ_YET: &[&str] = &[];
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

    #[test]
    fn vc1_elevation_and_grove_tokens_meet_wcag_aa() {
        let t = Tokens::load().unwrap();
        for role in ["window", "window-active", "panel", "card"] {
            assert!(t.elevation(role).is_some(), "missing elevation.{role}");
        }
        let light_ink = t.light.get("paper-raised");
        let dark_ink = t.dark.get("paper-sunken");
        let dark_paper = t.dark.get("paper");
        for dye in t.grove.names() {
            let light_tile = t.grove_palette(false).get(dye);
            let dark_tile = t.grove_palette(true).get(dye);
            let light_ratio = contrast(light_ink, light_tile);
            let dark_ink_ratio = contrast(dark_ink, dark_tile);
            let dark_surface_ratio = contrast(dark_tile, dark_paper);
            assert!(
                light_ratio >= 4.5,
                "light grove.{dye} ink contrast {light_ratio:.2}:1 < 4.5"
            );
            assert!(
                dark_ink_ratio >= 4.5,
                "dark grove.{dye} ink contrast {dark_ink_ratio:.2}:1 < 4.5"
            );
            assert!(
                dark_surface_ratio >= 4.5,
                "dark grove.{dye} on paper contrast {dark_surface_ratio:.2}:1 < 4.5"
            );
        }
        // Light ink-3 meets >= 3.8:1 on paper (#1539).
        assert!(contrast(t.light.get("ink-3"), t.light.get("paper")) >= 3.8);
    }

    #[test]
    fn narrow_breakpoint_is_640_strictly_below_and_scale_independent() {
        let t = Tokens::load().unwrap();
        let bp = t.narrow_breakpoint().unwrap();
        assert_eq!(bp.logical_px(), 640);
        assert_eq!(bp.max_width_px(), 639);
        assert_eq!(t.app("narrow-breakpoint"), Some(640.0));
        // Strictly below 640: 639 is narrow, 640 and 641 are wide.
        assert!(bp.is_narrow(639));
        assert!(!bp.is_narrow(640));
        assert!(!bp.is_narrow(641));
        assert!(bp.is_narrow(0));
        // Independent of device-pixel scale factor (1x, 2x, 3x).
        for scale in [1_u32, 2, 3] {
            assert!(
                bp.is_narrow_at_scale(639 * scale, scale),
                "639 logical px at {scale}x must be narrow"
            );
            assert!(
                bp.is_narrow_at_scale(640 * scale - 1, scale),
                "just under 640 logical px at {scale}x must be narrow"
            );
            assert!(
                !bp.is_narrow_at_scale(640 * scale, scale),
                "640 logical px at {scale}x must be wide"
            );
            assert!(
                !bp.is_narrow_at_scale(641 * scale, scale),
                "641 logical px at {scale}x must be wide"
            );
        }
    }

    #[test]
    fn missing_or_invalid_narrow_breakpoint_is_rejected() {
        let missing = TOKENS_JSON.replace("\"narrow-breakpoint\": 640,\n", "");
        let err = Tokens::parse(&missing)
            .unwrap()
            .narrow_breakpoint()
            .unwrap_err();
        assert!(err.contains("narrow-breakpoint"), "{err}");

        for bad in ["0", "-640", "639.5"] {
            let mutated = TOKENS_JSON.replace(
                "\"narrow-breakpoint\": 640",
                &format!("\"narrow-breakpoint\": {bad}"),
            );
            let err = Tokens::parse(&mutated)
                .unwrap()
                .narrow_breakpoint()
                .unwrap_err();
            assert!(err.contains("narrow-breakpoint"), "{bad}: {err}");
        }
    }
}
