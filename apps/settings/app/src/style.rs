//! Settings' own layout on top of the kit. Every size is a token and every colour a named colour
//! or a token.

use alder_tokens::{Palette, Rgba, Tokens};

fn hex(c: Rgba) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
}

fn swatches(tokens: &Tokens, palette: &Palette, dark: bool) -> String {
    let ink = palette.get("accent-ink");
    tokens
        .accent_order()
        .filter_map(|name| {
            let (light, night) = tokens.accent(name)?;
            let colour = hex(if dark { night } else { light });
            let ink = hex(ink);
            Some(format!(
                ".settings button.swatch.{name} {{ background: {colour}; color: {ink}; }}\n\
                 .settings button.swatch.{name}.on {{ box-shadow: 0 0 0 4px {colour}, inset 0 0 0 0 {colour}; outline: 2px solid @alder-paper-raised; outline-offset: 0; }}\n"
            ))
        })
        .collect()
}

/// The stylesheet for the light or the dark appearance.
pub fn css(tokens: &Tokens, dark: bool) -> Result<String, String> {
    let app = |key: &str| tokens.app(key).ok_or_else(|| format!("missing app.{key}"));
    let space = |key: &str| {
        tokens
            .space(key)
            .ok_or_else(|| format!("missing space.{key}"))
    };
    let side = app("settings-sidebar-width")? - 2.0 * app("sidebar-pad")?;
    let palette = if dark { &tokens.dark } else { &tokens.light };
    let swatches = swatches(tokens, palette, dark);
    let layout = format!(
        r#"
.settings .alder-side {{ min-width: {side}px; padding-top: 0; }}
.settings .side-head {{ min-height: {header}px; }}
.settings .side-head label {{ font-weight: 700; font-size: {large}px; }}
.settings .side-head button.alder-tool:disabled, .settings .side-head button.alder-tool:disabled image {{ opacity: 1; filter: none; color: @alder-ink-2; }}
.settings button.alder-row.on {{ background: @alder-fill-2; color: @alder-ink; }}
.settings button.alder-row.on image.alder-icon {{ color: @alder-ink-2; }}
.settings separator.group {{ margin: {sm}px {md}px; background: @alder-hairline; }}
.settings .alder-header .alder-rule {{ opacity: 0; }}
.settings .header-title {{ font-weight: 700; font-size: {large}px; }}
.settings .page {{ padding: {xs}px 0 {group}px; }}
.settings .group-title {{ font-weight: 700; font-size: {large}px; margin: {group}px {xxs}px {md}px; }}
.settings .group-title.first {{ margin-top: {md}px; }}
.settings .list {{ background: @alder-paper-raised; border-radius: {card}px; box-shadow: 0 0 0 1px @alder-hairline; }}
.settings .list-row {{ min-height: {row}px; padding: 0 {lg}px; }}
.settings .list-row + .list-row {{ border-top: 1px solid @alder-hairline; }}
.settings button.list-row {{ border-radius: 0 0 {card}px {card}px; background: none; box-shadow: none; }}
.settings button.list-row:hover {{ background: @alder-fill-1; }}
.settings .row-title {{ font-weight: 560; }}
.settings .hint {{ color: @alder-ink-2; font-size: {small}px; }}
.settings .note {{ color: @alder-ink-3; font-size: {small}px; }}
.settings .value {{ color: @alder-ink-2; font-weight: 400; }}
.settings .alder-side .alder-badge {{ background: @alder-accent; color: @alder-accent-ink; }}
.settings button.pick {{ padding: {sm}px {sm}px {md}px; border-radius: {card}px; background: @alder-paper-raised; box-shadow: 0 0 0 1px @alder-hairline; }}
.settings button.pick.on {{ box-shadow: 0 0 0 2px @alder-accent, 0 0 0 5px @alder-accent-soft; }}
.settings .preview {{ border-radius: {sm}px; }}
.settings .caption {{ font-weight: 560; padding-top: {md}px; }}
.settings .radio {{ min-width: {radio}px; min-height: {radio}px; border-radius: {pill}px; box-shadow: inset 0 0 0 1px @alder-ink-3; -gtk-icon-size: {tick}px; }}
.settings .radio.on {{ background: @alder-accent; box-shadow: none; color: @alder-accent-ink; }}
.settings button.swatch {{ min-width: {swatch}px; min-height: {swatch}px; padding: 0; border-radius: {pill}px; border: none; -gtk-icon-size: {tick_lg}px; }}
.settings button.pick:focus-visible, .settings button.swatch:focus-visible, .settings button.list-row:focus-visible {{ outline: 2px solid @alder-accent; outline-offset: 2px; }}
"#,
        header = app("header-height")?,
        large = tokens.type_size("body"),
        small = tokens.type_size("small"),
        xxs = space("1")? / 2.0,
        xs = space("1")?,
        sm = space("2")?,
        md = space("2")?,
        lg = space("4")?,
        group = app("settings-group-gap")?,
        card = tokens.radius("card"),
        pill = tokens.radius("pill"),
        row = app("settings-row-height")?,
        radio = app("radio")?,
        tick = app("radio")? - space("1")?,
        swatch = app("swatch")?,
        tick_lg = app("icon-sm")?,
    );
    Ok(layout + &swatches)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sheet_has_every_accent_in_both_appearances() {
        let tokens = Tokens::load().unwrap();
        for dark in [false, true] {
            let sheet = css(&tokens, dark).unwrap();
            for name in tokens.accent_order() {
                assert!(
                    sheet.contains(&format!("button.swatch.{name}.on")),
                    "{name}"
                );
            }
        }
    }
}
