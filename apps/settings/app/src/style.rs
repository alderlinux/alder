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
.settings separator.group {{ margin: {sm}px {md}px; background: @alder-hairline; }}
.settings .alder-header .alder-rule {{ opacity: 0; }}
.settings .header-title {{ font-weight: 700; font-size: {large}px; }}
.settings .page {{ padding: {xs}px 0 {group}px; }}
.settings .group-title {{ font-weight: 700; font-size: {large}px; margin: {group}px {xxs}px {md}px; }}
.settings .group-title.first {{ margin-top: {md}px; }}
.settings .list {{ background: @alder-paper-raised; border-radius: {card}px; box-shadow: 0 0 0 1px @alder-hairline; }}
.settings .list-row {{ min-height: {row}px; padding: 0 {lg}px; }}
.settings .list-row + .list-row {{ border-top: 1px solid @alder-hairline; }}
.settings button.list-row.wallpaper-row {{ min-height: {row}px; padding: 0 {lg}px; border-radius: 0 0 {card}px {card}px; background: none; box-shadow: none; font-weight: inherit; }}
.settings button.list-row.wallpaper-row:hover {{ background: @alder-fill-1; }}
.settings .row-title {{ font-weight: 560; }}
.settings .hint {{ color: @alder-ink-2; font-size: {small}px; }}
.settings .note {{ color: @alder-ink-3; font-size: {small}px; }}
.settings .value {{ color: @alder-ink-2; font-weight: 400; }}
.settings .page.alone {{ padding-top: {md}px; }}
.settings button.list-row.single {{ padding: {sm}px {lg}px; border-radius: {card}px; background: none; box-shadow: none; font-weight: inherit; }}
.settings button.list-row.single:hover {{ background: @alder-fill-1; }}
.settings button.list-row:focus-visible {{ outline: 2px solid @alder-accent; outline-offset: 2px; }}
.settings .list-row.fact-row {{ min-height: {fact}px; }}
.settings .fact {{ font-weight: 500; }}
.settings .about-head {{ padding: {lg}px {xs}px {xs}px; border-spacing: {lg}px; }}
.settings .about-title {{ font-weight: 640; font-size: {heading}px; }}
.settings .about-tile {{ padding: {sm}px; margin-right: {lg}px; border-radius: {sm}px; background: @alder-fill-2; }}
.settings .about-out {{ color: @alder-ink-3; margin-left: {lg}px; }}
.settings .alder-side .alder-badge {{ background: @alder-accent; color: @alder-accent-ink; }}
.settings button.pick {{ padding: {sm}px {sm}px {md}px; border-radius: {card}px; background: @alder-paper-raised; box-shadow: 0 0 0 1px @alder-hairline; }}
.settings button.pick.on {{ box-shadow: 0 0 0 2px @alder-accent, 0 0 0 5px @alder-accent-soft; }}
.settings .preview {{ border-radius: {sm}px; }}
.settings .caption {{ font-weight: 560; padding-top: {md}px; }}
.settings .radio {{ min-width: {radio}px; min-height: {radio}px; border-radius: {pill}px; box-shadow: inset 0 0 0 1px @alder-ink-3; -gtk-icon-size: {tick}px; }}
.settings .radio.on {{ background: @alder-accent; box-shadow: none; color: @alder-accent-ink; }}
.settings button.swatch {{ min-width: {swatch}px; min-height: {swatch}px; padding: 0; border-radius: {pill}px; border: none; -gtk-icon-size: {tick_lg}px; }}
.settings button.pick:focus-visible, .settings button.swatch:focus-visible, .settings button.list-row.wallpaper-row:focus-visible {{ outline: 2px solid @alder-accent; outline-offset: 2px; }}
.wallpaper-dialog {{ background: @alder-paper; }}
.wallpaper-dialog .wp-head {{ min-height: {dlg_head}px; padding: 0 {dlg_side_pad}px 0 {dlg_pad}px; border-bottom: 1px solid @alder-hairline; }}
.wallpaper-dialog .wp-title {{ font-weight: 650; font-size: {body_lg}px; }}
.wallpaper-dialog .wp-body {{ padding: {dlg_body_top}px {dlg_pad}px {dlg_body_bottom}px; }}
.wallpaper-dialog .wp-group-title {{ font-weight: 700; font-size: {large}px; margin: {lg}px {xxs}px {sm}px; }}
.wallpaper-dialog .wp-group-title.first {{ margin-top: 0; }}
.wallpaper-dialog .wp-preview {{ border-radius: {sm}px; }}
.wallpaper-dialog .wp-add-preview {{ border-radius: {sm}px; background: @alder-fill-1; box-shadow: inset 0 0 0 1px @alder-hairline; color: @alder-ink-2; }}
.wallpaper-dialog button.wp-add:hover .wp-add-preview {{ background: @alder-fill-2; }}
.wallpaper-dialog .wp-foot {{ padding: {dlg_act_top}px {dlg_pad}px {dlg_act_bottom}px; }}
.wallpaper-dialog button.wp-done {{ min-height: {dlg_btn_height}px; padding: 0 {dlg_btn_pad}px; border-radius: {control}px; background: @alder-fill-2; box-shadow: none; font-weight: 560; }}
.wallpaper-dialog button.wp-done:hover {{ background: @alder-fill-3; }}
.wallpaper-dialog button.wp-done:focus-visible {{ outline: 2px solid @alder-accent; outline-offset: 2px; }}
"#,
        header = app("header-height")?,
        large = tokens.type_size("body"),
        body_lg = tokens.type_size("body-lg"),
        small = tokens.type_size("small"),
        xxs = space("1")? / 2.0,
        xs = space("1")?,
        sm = space("2")?,
        md = space("2")?,
        lg = space("4")?,
        group = app("settings-group-gap")?,
        card = tokens.radius("card"),
        control = tokens.radius("control"),
        pill = tokens.radius("pill"),
        row = app("settings-row-height")?,
        radio = app("radio")?,
        heading = tokens.type_size("heading"),
        fact = app("settings-row-height")? - space("2")?,
        tick = app("radio")? - space("1")?,
        swatch = app("swatch")?,
        tick_lg = app("icon-sm")?,
        dlg_head = app("dlg-head-height")?,
        dlg_pad = app("dlg-pad")?,
        dlg_side_pad = app("dlg-side-pad")?,
        dlg_body_top = app("dlg-body-top")?,
        dlg_body_bottom = app("dlg-body-bottom")?,
        dlg_act_top = app("dlg-act-top")?,
        dlg_act_bottom = app("dlg-act-bottom")?,
        dlg_btn_height = app("dlg-btn-height")?,
        dlg_btn_pad = app("dlg-btn-pad")?,
    );
    let knob = if dark {
        "@alder-ink"
    } else {
        "@alder-accent-ink"
    };
    let shade = hex(palette.get("shadow"));
    let devices = format!(
        r#"
.settings .list button.device {{ padding: 0; border-radius: 0; background: none; box-shadow: none; }}
.settings .list button.device:first-child {{ border-radius: {card}px {card}px 0 0; }}
.settings .list button.device + button.device, .settings .list button.device + .list-row {{ border-top: 1px solid @alder-hairline; }}
.settings .list button.device:hover {{ background: @alder-fill-1; }}
.settings .list button.device > .list-row {{ min-height: {device}px; border: none; }}
.settings button .hint {{ font-weight: 400; }}
.settings .list-row.tight {{ min-height: {tight}px; }}
.settings .glyph {{ border-radius: {control}px; background: @alder-fill-2; color: @alder-ink-2; }}
.settings .glyph.busy {{ background: @alder-accent-soft; color: @alder-accent-text; }}
.settings scale {{ padding: 0; min-height: {knob_side}px; }}
.settings scale trough {{ min-height: {track}px; border-radius: {pill}px; background: @alder-fill-3; border: none; }}
.settings scale highlight {{ background: @alder-accent; border-radius: {pill}px; border: none; }}
.settings scale.balance highlight {{ background: none; }}
.settings scale slider {{ min-width: {knob_side}px; min-height: {knob_side}px; margin: -{pull}px; border-radius: {pill}px; background: {knob}; border: none; box-shadow: 0 1px 4px alpha({shade}, 0.3); }}
.settings .number {{ color: @alder-ink-2; font-size: {small}px; font-feature-settings: "tnum"; }}
.settings button.mute {{ padding: 0; min-width: {radio}px; min-height: {radio}px; background: none; box-shadow: none; color: @alder-ink-2; }}
.settings progressbar.level trough, .settings progressbar.level progress {{ min-height: {track}px; border-radius: {pill}px; border: none; }}
.settings progressbar.level trough {{ background: @alder-fill-3; }}
.settings progressbar.level progress {{ background: @alder-accent; }}
.settings .segmented {{ padding: {xxs}px; border-radius: {control}px; background: @alder-fill-2; }}
.settings .segmented button {{ background: none; box-shadow: none; border: none; color: @alder-ink-2; font-weight: 540; min-height: {segment}px; padding: 0 {md}px; border-radius: {chip}px; }}
.settings .segmented button.on {{ background: {on}; color: @alder-ink; }}
.settings .glyph.ok {{ background: @alder-ok-soft; color: @alder-ok-text; }}
.settings .glyph.danger {{ background: @alder-danger-soft; color: @alder-danger-text; }}
.settings .updates-page {{ padding-top: {lg}px; }}
.settings .updates-hero {{ padding: {hero_pad}px; }}
.settings .updates-hero-title {{ font-weight: 640; font-size: {title}px; }}
.settings .updates-hero-icon {{ border-radius: {tile}px; }}
.settings .updates-note {{ color: @alder-ink-3; font-size: {small}px; margin-top: {xxs}px; }}
.settings .updates-section-head {{ margin: {group}px {xxs}px {sm}px; }}
.settings .updates-section-head.first {{ margin-top: {sm}px; }}
.settings .updates-section-title {{ font-size: {caption}px; font-weight: 640; color: @alder-ink-3; letter-spacing: 0.06em; }}
.settings .updates-section-meta {{ font-size: {caption}px; font-weight: 500; color: @alder-ink-3; }}
.settings .updates-tag {{ background: @alder-fill-1; box-shadow: inset 0 0 0 1px @alder-hairline; color: @alder-ink-3; font-weight: 500; }}
.settings .dep-ver {{ min-width: {dep_ver}px; font-size: {body}px; font-weight: 620; color: @alder-ink; font-feature-settings: "tnum"; }}
.settings .dep-ver.muted {{ color: @alder-ink-2; }}
.settings .dep-title-muted {{ font-weight: 480; color: @alder-ink-2; }}
.settings .dep-meta {{ color: @alder-ink-3; font-size: {small}px; }}
.settings .updates-layer-status {{ color: @alder-ink-2; font-size: {small}px; }}
.settings .updates-head-meta {{ color: @alder-ink-3; font-size: {small}px; margin-left: {sm}px; font-feature-settings: "tnum"; }}
.settings button.updates-check-btn {{ background: transparent; box-shadow: none; color: @alder-ink-2; font-weight: 540; }}
.settings button.updates-check-btn:hover {{ background: @alder-fill-1; color: @alder-ink; }}
.settings switch {{ min-width: {switch_room}px; min-height: {knob_side}px; padding: {switch_inset}px {switch_side}px; }}
.settings switch > slider {{ min-width: {knob_side}px; min-height: {knob_side}px; margin: 0; }}
.settings dropdown.choice arrow {{ -gtk-icon-source: -gtk-icontheme("chevron-down-symbolic"); -gtk-icon-size: {chevron}px; min-width: {chevron}px; min-height: {chevron}px; color: @alder-ink-2; }}
.settings .caption-before {{ color: @alder-ink-2; font-size: {small}px; }}
.settings dropdown.choice > button {{ min-height: {control_height}px; padding: 0 {md}px; border: none; box-shadow: none; border-radius: {control}px; background: @alder-fill-2; font-weight: 560; }}
.settings dropdown.choice > button:hover {{ background: @alder-fill-3; }}
.settings dropdown.choice > button:focus-visible {{ outline: 2px solid @alder-accent; outline-offset: 2px; }}
.settings button.device:focus-visible, .settings button.mute:focus-visible, .settings .segmented button:focus-visible {{ outline: 2px solid @alder-accent; outline-offset: -2px; }}
"#,
        card = tokens.radius("card"),
        control = tokens.radius("control"),
        chip = tokens.radius("chip"),
        pill = tokens.radius("pill"),
        device = app("settings-row-height")? + space("1")?,
        tight = app("settings-row-tight")?,
        track = app("slider-track")?,
        knob_side = app("slider-knob")?,
        pull = (app("slider-knob")? - app("slider-track")?) / 2.0,
        small = tokens.type_size("small"),
        caption = tokens.type_size("caption"),
        body = tokens.type_size("body"),
        title = tokens.type_size("title"),
        tile = tokens.radius("tile"),
        hero_pad = space("5")?,
        lg = space("4")?,
        sm = space("2")?,
        group = app("settings-group-gap")?,
        dep_ver = app("settings-fact-width")? / 2.0,
        radio = app("radio")?,
        xxs = space("1")? / 2.0,
        md = space("3")?,
        // The switch is two knobs wide inside; what is left of its size is the inset.
        switch_room = 2.0 * app("slider-knob")?,
        switch_side = (app("switch-width")? - 2.0 * app("slider-knob")?) / 2.0,
        switch_inset = (app("switch-height")? - app("slider-knob")?) / 2.0,
        chevron = app("settings-chevron")?,
        control_height = app("button-height")?,
        segment = app("settings-glyph")? - space("1")? / 2.0,
        on = if dark {
            "@alder-fill-3"
        } else {
            "@alder-paper-raised"
        },
    );
    Ok(layout + &devices + &swatches)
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
