//! libadwaita's named colours, from the tokens.
//!
//! libadwaita 1.10 reads its colours from `@define-color` names (and exposes them as CSS
//! variables defaulting to those names). A user's `~/.config/gtk-4.0/gtk.css` loads after the
//! library's own sheet, so re-declaring the names there recolours every libadwaita and GTK 4 app,
//! including the accent, which the Settings portal alone would snap to one of GNOME's nine.
//!
//! The output holds colour definitions and the media queries that choose between them (light,
//! more contrast, dark), and nothing else (claim T3): no selector, no size, no widget.

use alder_tokens::{Palette, Rgba, Tokens};

use crate::choice::{Choice, Mode, palette};
use crate::colour::{css, most_legible};

/// Where a libadwaita name takes its colour from.
enum Source {
    /// A token of the palette, as it is.
    Token(&'static str),
    /// Text on a coloured fill: whichever of the palette's two inks reads better on the token.
    InkOn(&'static str),
}

/// libadwaita's names and the tokens they follow, in the order the output lists them.
const NAMES: &[(&str, Source)] = &[
    ("window_bg_color", Source::Token("paper")),
    ("window_fg_color", Source::Token("ink")),
    ("view_bg_color", Source::Token("paper-raised")),
    ("view_fg_color", Source::Token("ink")),
    ("headerbar_bg_color", Source::Token("paper")),
    ("headerbar_fg_color", Source::Token("ink")),
    ("headerbar_border_color", Source::Token("hairline-strong")),
    ("headerbar_backdrop_color", Source::Token("paper")),
    ("headerbar_shade_color", Source::Token("hairline")),
    (
        "headerbar_darker_shade_color",
        Source::Token("hairline-strong"),
    ),
    ("sidebar_bg_color", Source::Token("paper-side")),
    ("sidebar_fg_color", Source::Token("ink")),
    ("sidebar_backdrop_color", Source::Token("paper-side")),
    ("sidebar_shade_color", Source::Token("hairline")),
    ("sidebar_border_color", Source::Token("hairline")),
    ("secondary_sidebar_bg_color", Source::Token("paper-side")),
    ("secondary_sidebar_fg_color", Source::Token("ink")),
    (
        "secondary_sidebar_backdrop_color",
        Source::Token("paper-side"),
    ),
    ("secondary_sidebar_shade_color", Source::Token("hairline")),
    ("secondary_sidebar_border_color", Source::Token("hairline")),
    ("card_bg_color", Source::Token("paper-raised")),
    ("card_fg_color", Source::Token("ink")),
    ("card_shade_color", Source::Token("hairline")),
    ("dialog_bg_color", Source::Token("paper")),
    ("dialog_fg_color", Source::Token("ink")),
    ("popover_bg_color", Source::Token("paper-raised")),
    ("popover_fg_color", Source::Token("ink")),
    ("popover_shade_color", Source::Token("hairline")),
    ("thumbnail_bg_color", Source::Token("paper-sunken")),
    ("thumbnail_fg_color", Source::Token("ink")),
    ("shade_color", Source::Token("hairline")),
    ("scrollbar_outline_color", Source::Token("paper-raised")),
    ("accent_bg_color", Source::Token("accent")),
    ("accent_fg_color", Source::Token("accent-ink")),
    ("accent_color", Source::Token("accent-text")),
    ("destructive_bg_color", Source::Token("danger")),
    ("destructive_fg_color", Source::InkOn("danger")),
    ("destructive_color", Source::Token("danger-text")),
    ("success_bg_color", Source::Token("ok")),
    ("success_fg_color", Source::InkOn("ok")),
    ("success_color", Source::Token("ok-text")),
    ("warning_bg_color", Source::Token("warn")),
    ("warning_fg_color", Source::InkOn("warn")),
    ("warning_color", Source::Token("warn-text")),
    ("error_bg_color", Source::Token("danger")),
    ("error_fg_color", Source::InkOn("danger")),
    ("error_color", Source::Token("danger-text")),
];

/// The libadwaita names and their colours for one complete palette.
pub fn colours(p: &Palette) -> Vec<(&'static str, Rgba)> {
    NAMES
        .iter()
        .map(|(name, from)| {
            let c = match from {
                Source::Token(t) => p.get(t),
                Source::InkOn(t) => most_legible(p.get(t), &[p.get("accent-ink"), p.get("ink")]),
            };
            (*name, c)
        })
        .collect()
}

fn definitions(p: &Palette, indent: &str, only_changed_from: Option<&Palette>) -> String {
    let before = only_changed_from.map(colours);
    colours(p)
        .iter()
        .enumerate()
        .filter(|(i, (_, c))| {
            before
                .as_ref()
                .is_none_or(|b| b.get(*i).map(|(_, o)| o) != Some(c))
        })
        .map(|(_, (name, c))| format!("{indent}@define-color {name} {};\n", css(*c)))
        .collect()
}

/// The colour definitions for `~/.config/gtk-4.0/gtk.css`: the light palette, what changes for
/// "more contrast", and warm charcoal under `prefers-color-scheme: dark`. `None` for a
/// name the tokens do not define.
pub fn gtk4_colours(tokens: &Tokens, choice: &Choice) -> Option<String> {
    let light = palette(tokens, Mode::Light, choice)?;
    let dark = palette(tokens, Mode::Dark, choice)?;
    let more = tokens.light_contrast.clone();
    let light_more = light.clone().overlaid(&more);

    let mut s = String::new();
    s.push_str(&definitions(&light, "", None));
    s.push_str("\n@media (prefers-contrast: more) {\n");
    s.push_str(&definitions(&light_more, "  ", Some(&light)));
    s.push_str("}\n\n@media (prefers-color-scheme: dark) {\n");
    s.push_str(&definitions(&dark, "  ", None));
    s.push_str("}\n");
    Some(s)
}

/// The definitions for one palette with no media query: what GTK 3 reads.
pub fn definitions_for(p: &Palette) -> String {
    definitions(p, "", None)
}
