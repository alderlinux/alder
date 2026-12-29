//! The stylesheet text. Every value is a token: colours by name from the palette, radii, spacing,
//! type sizes and the font family from `tokens.json`.

use alder_tokens::{Palette, Tokens};

use crate::colour::rgba;

/// Border / inner edge token for frosted vs. opaque panels (`#1541`).
/// When blur is off, swap the white catch-light `@alder-frost-edge` for `@alder-hairline-strong`.
fn panel_edge(blur: bool) -> &'static str {
    if blur {
        "@alder-frost-edge"
    } else {
        "@alder-hairline-strong"
    }
}

/// Outer elevation shadow for floating panels. Frosted panels pair their inner `@alder-frost-edge`
/// catch-light with a crisp outer `1px` dark hairline so light frost separates cleanly from bright
/// skies and dark frost separates from charcoal backdrops (`#1541`).
fn panel_shadow(p: &Palette, blur: bool) -> String {
    let shadow = rgba_alpha(p, "shadow", 0.34);
    let shadow_soft = rgba_alpha(p, "shadow", 0.14);
    if blur {
        let dark = crate::colour::luminance(p.get("paper")) < 0.5;
        let ring = rgba_alpha(p, "shadow", if dark { 0.42 } else { 0.14 });
        format!("0 0 0 1px {ring}, 0 1px 2px {shadow_soft}, 0 14px 44px -8px {shadow}")
    } else {
        format!("0 1px 2px {shadow_soft}, 0 14px 44px -8px {shadow}")
    }
}

/// The whole shell stylesheet for one palette. Blur on: panels and the bar are the frosted tokens
/// (`frost-*`), drawn over whatever the compositor blurs behind them. Blur off: the opaque
/// `solid-*` tokens.
pub fn shell_stylesheet(t: &Tokens, p: &Palette, blur: bool) -> String {
    let c = |name: &str| rgba(p.get(name));
    let font = t.font("ui").unwrap_or("sans-serif");
    let mono = t.font("mono").unwrap_or("monospace");
    let (bar, panel) = if blur {
        ("frost-bar", "frost-panel")
    } else {
        ("solid-bar", "solid-panel")
    };
    let edge = panel_edge(blur);
    let pshadow = panel_shadow(p, blur);
    let sp = |n: &str| t.space(n).unwrap_or(0.0);
    // GTK 4.24 turns a backdrop-filter into a blur request to the compositor (see frost.rs).
    let backdrop = if blur {
        format!("backdrop-filter: blur({}px);", t.shell("blur"))
    } else {
        String::new()
    };
    let mut s = String::new();
    // Named colours for every token, so any component can say `@alder-ink-2`.
    for name in p.names() {
        s.push_str(&format!("@define-color alder-{name} {};\n", c(name)));
    }
    s.push_str(&format!(
        "
* {{ font-family: \"{font}\", sans-serif; font-size: {body}px; font-feature-settings: \"cv11\", \"ss03\", \"calt\"; }}
.mono {{ font-family: \"{mono}\", monospace; }}

window.alder-surface {{ background: transparent; color: @alder-shell-ink; }}
/* The wallpaper's fallback while the picture loads or is missing: the paper, never black. */
window.alder-wallpaper {{ background: @alder-paper; }}

/* Toasts: the notification presenter. 372 wide, panel radius, 8 above the bar. */
.toast {{
  background: {panel_bg}; {backdrop}
  color: @alder-shell-ink;
  border-radius: {panel_r}px;
  border: 1px solid {edge};
  box-shadow: {pshadow};
  padding: {sp3}px {sp4}px {sp3}px {sp3}px;
  min-width: {toast_w}px;
}}
.toast .app-icon {{ border-radius: {tile_r}px; }}
.toast .title {{ font-weight: 600; font-size: {body_lg}px; }}
.toast .age {{ color: @alder-ink-3; font-size: {small}px; }}
.toast .body {{ color: @alder-ink-2; font-size: {body}px; }}
.toast.critical {{ border-color: @alder-danger; }}
.toast .close {{ opacity: 0; min-width: 0; min-height: 0; padding: 2px; border-radius: {chip_r}px;
  background: @alder-fill-2; box-shadow: none; border: none; color: @alder-ink-2; }}
.toast:hover .close {{ opacity: 1; }}
.toast button.action {{ background: @alder-fill-2; color: @alder-ink; border: none; box-shadow: none;
  border-radius: {control_r}px; padding: 4px {sp3}px; font-size: {small}px; font-weight: 600; min-height: 0; }}
.toast button.action:hover {{ background: @alder-fill-3; }}
.toast button.action.primary {{ background: @alder-accent; color: @alder-accent-ink; }}
",
        body = t.type_size("body"),
        body_lg = t.type_size("body-lg"),
        small = t.type_size("small"),
        panel_bg = c(panel),
        panel_r = t.radius("panel"),
        tile_r = t.radius("tile"),
        chip_r = t.radius("chip"),
        control_r = t.radius("control"),
        sp3 = sp("3"),
        sp4 = sp("4"),
        toast_w = t.shell("toast-width"),
    ));
    // The bar's colours are emitted here so the bar and the toasts agree on what frost is.
    s.push_str(&format!(".alder-bar-bg {{ background: {}; }}\n", c(bar)));
    s.push_str(&format!(
        "
/* The taskbar (03-taskbar.png, shell.css in the mockup sources): docked, full width, no radius. */
window.alder-bar {{
  background: {bar_bg}; {backdrop}
  color: @alder-shell-ink;
  border-radius: {bar_r}px;
  box-shadow: inset 0 1px 0 {edge}, 0 -1px 0 {bar_line};
}}
window.alder-bar .tb {{ padding: 0 6px; }}
window.alder-bar button {{ background: none; border: none; box-shadow: none; padding: 0; min-height: 0; min-width: 0;
  color: @alder-ink-2; }}
window.alder-bar .tb-btn {{ min-height: 40px; border-radius: {tile_r}px; }}
window.alder-bar .tb-mark {{ min-width: 44px; min-height: 44px; }}
window.alder-bar .tb-grid {{ min-width: {grid}px; }}
window.alder-bar .tb-mark image {{ color: @alder-shell-ink; -gtk-icon-palette: warning @alder-accent; }}
window.alder-bar .tb-btn:hover {{ background: @alder-fill-1; }}

/* The pager: the current desktop by name, the others as dots (filled has windows, ring is empty). */
window.alder-bar .pager {{ padding: 0 9px 0 5px; }}
window.alder-bar .pager .current {{ min-height: 26px; padding: 0 10px; border-radius: {sp2}px; background: @alder-fill-2;
  box-shadow: inset 0 0 0 1px @alder-hairline; font-weight: 560; font-size: {pager_fs}px; color: @alder-shell-ink; }}
window.alder-bar .pager .dot-btn {{ min-width: 14px; min-height: 26px; }}
window.alder-bar .pager .dot {{ min-width: 7px; min-height: 7px; border-radius: 9px; background: @alder-ink-3; opacity: 0.7; }}
window.alder-bar .pager .dot.vacant {{ background: none; box-shadow: inset 0 0 0 1.5px @alder-ink-3; opacity: 0.6; }}
window.alder-bar .tb-sep {{ min-width: 1px; min-height: 18px; background: @alder-hairline; margin: 0 4px; }}
window.alder-bar .grove-pill {{ min-height: 26px; padding: 0 9px 0 5px; border-radius: {sp2}px;
  background: @alder-fill-1; box-shadow: inset 0 0 0 1px @alder-hairline; color: @alder-shell-ink; }}
window.alder-bar .grove-pill:hover {{ background: @alder-fill-2; }}
window.alder-bar .grove-pill .grove-name {{ font-size: {pager_fs}px; font-weight: 560; color: @alder-shell-ink; }}
window.alder-bar .grove-pill .grove-dot {{ min-width: 6px; min-height: 6px; border-radius: {pill}px; background: @alder-ink-3; }}
window.alder-bar .grove-pill .grove-dot.ok {{ background: @alder-ok; }}

/* One icon per app; windows of one app share it and show as marks under it. */
window.alder-bar .task {{ min-width: {item}px; min-height: {item}px; border-radius: {tile_r}px; }}
window.alder-bar .task:hover {{ background: @alder-fill-2; }}
window.alder-bar .task.focus {{ background: @alder-fill-2; box-shadow: inset 0 0 0 1px @alder-hairline; }}
window.alder-bar .task.attn {{ background: @alder-accent-soft; }}
window.alder-bar .task .app-icon {{ -gtk-icon-shadow: 0 1px 2px {icon_shadow}; }}
window.alder-bar .task .mark {{ min-width: 4px; min-height: 3px; border-radius: 3px; background: @alder-ink-3; }}
window.alder-bar .task .mark.only {{ min-width: 6px; }}
window.alder-bar .task.focus .mark, window.alder-bar .task.attn .mark {{ background: @alder-accent; }}
window.alder-bar .pager .named {{ padding: 0 8px; min-height: 24px; border-radius: 12px; font-size: 12px; color: @alder-ink-2; }}
window.alder-bar .task .mark.wide {{ min-width: 16px; }}
window.alder-bar .task .tb-progress {{ min-width: 24px; min-height: 3px; }}
window.alder-bar .task .tb-progress trough {{ min-width: 24px; min-height: 3px; border-radius: 3px; background: @alder-fill-2; border: none; }}
window.alder-bar .task .tb-progress progress {{ min-height: 3px; border-radius: 3px; background: @alder-accent; border: none; }}
window.alder-bar .task .tb-count {{ min-width: 14px; min-height: 14px; padding: 0 3px; border-radius: 7px; margin: 3px 2px 0 0;
  background: @alder-accent; color: @alder-accent-ink; font-size: 10px; font-weight: 600;
  font-variant-numeric: tabular-nums; font-feature-settings: \"cv11\", \"ss03\", \"calt\", \"tnum\"; }}

/* The clock: time over date, right aligned. */
window.alder-bar .clock {{ padding: 0 10px 0 11px; }}
window.alder-bar .clock .t {{ font-size: {clock_t}px; font-weight: 620;
  font-variant-numeric: tabular-nums; font-feature-settings: \"cv11\", \"ss03\", \"calt\", \"tnum\"; }}
window.alder-bar .clock .d {{ font-size: {clock_d}px; font-weight: 450; color: @alder-ink-2; }}
",
        bar_bg = c(bar),
        bar_r = t.shell("bar-radius"),
        grid = t.shell("bar-grid"),
        bar_line = rgba_alpha(p, "shadow", 0.09),
        tile_r = t.radius("tile"),
        pill = t.radius("pill"),
        sp2 = sp("2"),
        item = t.shell("bar-item"),
        icon_shadow = rgba_alpha(p, "shadow", 0.2),
        pager_fs = t.type_size("small"),
        clock_t = t.type_size("small"),
        clock_d = t.type_size("caption"),
    ));
    s.push_str(&launcher(t, p, blur));
    s.push_str(&quick_settings(t, p, blur));
    s.push_str(&centre(t, p, blur));
    s.push_str(&tray(t, p, blur));
    s.push_str(&previews(t, p, blur));
    s.push_str(&crate::widgets::build(t, p));
    s
}

/// The quick settings panel (`01-desktop-dark.png`, `05-quick-settings.png`): concentric 20px
/// frosted panel, 12px padding, 8px split tiles (tinted copper + 2px top copper bar when on),
/// brightness/volume sliders, thin 2px copper media progress rail, and footer.
fn quick_settings(t: &Tokens, p: &Palette, blur: bool) -> String {
    let c = |name: &str| rgba(p.get(name));
    let panel = if blur { "frost-panel" } else { "solid-panel" };
    let edge = panel_edge(blur);
    let pshadow = panel_shadow(p, blur);
    let backdrop = if blur {
        format!("backdrop-filter: blur({}px);", t.shell("blur"))
    } else {
        String::new()
    };
    let qs_r = t.space("5").unwrap_or(20.0);
    let qs_tile_r = t.space("2").unwrap_or(8.0);
    format!(
        "
/* Two surfaces: the media card, and the panel under it. Concentric: 20px outer, 12px pad, 8px tiles. */
.qs, .qs-media {{ background: {panel_bg}; {backdrop} color: @alder-shell-ink; border-radius: {qs_r}px;
  box-shadow: inset 0 0 0 1px {edge}, {pshadow}; }}
.qs .qs-body {{ padding: {sp3}px {sp3}px {sp2}px {sp3}px; }}
.qs .qtile {{ min-height: {tile_h}px; border-radius: {qs_tile_r}px; background: @alder-fill-2;
  box-shadow: inset 0 0 0 1px @alder-hairline; }}
.qs .qtile button {{ background: none; border: none; box-shadow: none; min-width: 0; min-height: 0; padding: 0;
  color: @alder-ink; border-radius: 0; }}
.qs .qtile .qt-main {{ border-radius: {qs_tile_r}px 0 0 {qs_tile_r}px; }}
.qs .qtile .qt-main.solo {{ border-radius: {qs_tile_r}px; }}
.qs .qtile .qt-chev {{ min-width: {arrow_w}px; border-radius: 0 {qs_tile_r}px {qs_tile_r}px 0;
  border-left: 1px solid @alder-hairline; }}
.qs .qtile button:hover {{ background: @alder-fill-1; }}
.qs .qtile.on {{ background: @alder-accent-soft;
  box-shadow: inset 0 2px 0 @alder-accent, inset 0 0 0 1px @alder-accent-border; }}
.qs .qtile.on button {{ color: @alder-accent-text; }}
.qs .qtile.on .qt-chev {{ border-left-color: @alder-accent-border; }}
.qs .qtile.on button:hover {{ background: {on_hover}; }}
.qs .qtile.off {{ opacity: 0.55; }}
/* Symbolic icons carry error, warning and success parts; in a tile they all take the tile's colour. */
.qs .qtile image {{ -gtk-icon-palette: error currentColor, warning currentColor, success currentColor; }}
.qs .qtile.off image {{ -gtk-icon-palette: error @alder-ink-3, warning @alder-ink-3, success @alder-ink-3; }}
.qs .qt-label {{ font-size: {small}px; font-weight: 500; line-height: 1.2; color: @alder-shell-ink; }}
.qs .m-title {{ font-weight: 600; }}
.qs .qs-sl {{ min-height: {sl_h}px; color: @alder-ink-2; }}
.qs .qs-bright scale {{ margin-right: {knob_h}px; }}
.qs .qs-end {{ background: none; border: none; box-shadow: none; min-width: {end}px; min-height: {end}px; padding: 0;
  border-radius: {control_r}px; color: @alder-ink-2; }}
.qs .qs-mute {{ background: none; border: none; box-shadow: none; min-width: 0; min-height: {end}px; padding: 0;
  border-radius: {control_r}px; color: @alder-ink-2; }}
.qs .qs-mute:hover {{ background: @alder-fill-2; }}
.qs .qs-end:hover {{ background: @alder-fill-2; }}
/* The volume row's arrow hangs a little into the panel's padding, as in the mockup. */
.qs menubutton.qs-end {{ background: none; box-shadow: none; padding: 0; margin-right: -{end_inset}px; }}
.qs menubutton.qs-end > button {{ background: none; border: none; box-shadow: none; outline: none; min-width: {end}px; min-height: {end}px;
  padding: 0; border-radius: {control_r}px; color: @alder-ink-2; }}
.qs menubutton.qs-end > button:hover {{ background: @alder-fill-2; }}
/* The knob's side margins leave it no width of its own, so its centre sits at the value. */
.qs scale {{ padding: 0; margin: 0; min-height: {knob}px; min-width: 0; }}
.qs scale trough {{ min-height: {track}px; margin: 0; border-radius: {pill}px; background: @alder-fill-3; border: none; outline: none; }}
.qs scale highlight {{ min-height: {track}px; margin: 0; background: @alder-accent; border-radius: {pill}px; border: none; }}
.qs scale slider {{ min-width: {knob}px; min-height: {knob}px; margin: -{knob_v}px -{knob_h}px; border-radius: {pill}px;
  background: @alder-knob; border: none; box-shadow: 0 0 0 1px {knob_ring}, 0 2px 5px {knob_shadow}; }}
.qs-media {{ padding: 0; }}
.qs-media .qs-media-row {{ padding: {sp3}px; }}
.qs-media .art {{ min-width: {art}px; min-height: {art}px; border-radius: {art_r}px; background: @alder-fill-2;
  box-shadow: 0 0 0 1px @alder-hairline-strong; color: @alder-ink-2; }}
.qs-media .m-title {{ font-size: {body}px; font-weight: 620; margin-top: 2px; }}
.qs-media .m-artist {{ font-size: {small}px; margin-top: 2px; color: @alder-ink-2; }}
.qs-media button {{ background: none; border: none; box-shadow: none; padding: 0; min-width: {end}px; min-height: {end}px;
  border-radius: {control_r}px; color: @alder-ink; }}
.qs-media button:hover {{ background: @alder-fill-2; }}
.qs-media button.play {{ min-width: {play}px; min-height: {play}px; border-radius: {pill}px;
  background: @alder-ink; color: @alder-paper; }}
.qs-media button.play:hover {{ background: @alder-ink-2; }}
.qs-media progressbar.qs-media-progress,
.qs-media progressbar.qs-media-progress > trough {{ min-height: 2px; border-radius: 0; background: @alder-fill-2;
  border: none; box-shadow: none; background-image: none; }}
.qs-media progressbar.qs-media-progress > trough > progress {{ min-height: 2px; border-radius: 0;
  background-color: @alder-accent; background-image: none; border: none; }}
.qs .qs-foot {{ min-height: {foot_h}px; padding: 0 10px 0 {sp4}px; border-top: 1px solid @alder-hairline;
  background: @alder-fill-1; font-size: {small}px; color: @alder-ink-2; border-radius: 0 0 {qs_r}px {qs_r}px; }}
.qs .qs-foot image {{ color: @alder-ink; }}
.qs .qs-foot .pct {{ font-weight: 600; color: @alder-ink; margin: 0 {sp1}px;
  font-variant-numeric: tabular-nums; font-feature-settings: \"cv11\", \"ss03\", \"calt\", \"tnum\"; }}
.qs .qs-foot .tool {{ background: none; border: none; box-shadow: none; min-width: {end}px; min-height: {end}px;
  padding: 0; border-radius: {control_r}px; color: @alder-ink; }}
.qs .qs-foot .tool:hover {{ background: @alder-fill-2; }}
.qs .qs-foot menubutton.tool {{ background: none; box-shadow: none; padding: 0; }}
.qs .qs-foot menubutton.tool > button {{ background: none; border: none; box-shadow: none; outline: none; min-width: {end}px; min-height: {end}px;
  padding: 0; border-radius: {control_r}px; color: @alder-ink; }}
.qs .qs-foot menubutton.tool > button:hover {{ background: @alder-fill-2; }}
.qs-menu {{ background: transparent; }}
.qs-menu contents {{ background: {panel_bg}; {backdrop} border-radius: {card_r}px; padding: 5px;
  border: 1px solid {edge}; box-shadow: {pshadow}; }}
.qs-menu-item {{ background: none; border: none; box-shadow: none; padding: 7px 14px; border-radius: {chip_r}px;
  color: @alder-ink; min-height: 0; }}
.qs-menu-item:hover {{ background: @alder-fill-2; }}

/* The taskbar's status group: tray chevron, network, volume, battery, in one button. */
window.alder-bar .status {{ padding: 0 10px; border-radius: {tile_r}px; min-height: 40px; }}
window.alder-bar .status.pressed {{ background: @alder-fill-2; box-shadow: inset 0 0 0 1px @alder-hairline; }}
window.alder-bar .status image {{ color: @alder-ink-2; }}
window.alder-bar .status label {{ color: @alder-ink-2; font-size: {small}px; font-weight: 560;
  font-variant-numeric: tabular-nums; font-feature-settings: \"cv11\", \"ss03\", \"calt\", \"tnum\"; }}
",
        panel_bg = c(panel),
        card_r = t.radius("card"),
        sp1 = t.space("1").unwrap_or(0.0),
        sp3 = t.space("3").unwrap_or(0.0),
        body = t.type_size("body"),
        tile_h = t.shell("qs-tile-height"),
        arrow_w = t.shell("qs-arrow-width") - 1.0,
        sl_h = t.shell("qs-slider-height"),
        end = t.shell("qs-end"),
        end_inset = t.shell("qs-end-inset"),
        track = t.shell("qs-track"),
        knob = t.shell("qs-knob"),
        knob_v = (t.shell("qs-knob") - t.shell("qs-track")) / 2.0,
        knob_h = t.shell("qs-knob") / 2.0,
        art = t.shell("qs-media-art"),
        art_r = t.shell("qs-art-radius"),
        play = t.shell("qs-media-play"),
        foot_h = t.shell("qs-foot-height") - 1.0,
        knob_ring = rgba(p.get("shadow").faded(0.15)),
        knob_shadow = rgba(p.get("shadow").faded(0.25)),
        control_r = t.radius("control"),
        chip_r = t.radius("chip"),
        tile_r = t.radius("tile"),
        pill = t.radius("pill"),
        sp2 = t.space("2").unwrap_or(0.0),
        sp4 = t.space("4").unwrap_or(0.0),
        small = t.type_size("small"),
        on_hover = rgba(p.get("accent").faded(0.14)),
    )
}

/// The notification centre and calendar (`06-notifications.png`): two frosted cards, history
/// grouped by app in lighter cards inside the first, a Monday-first month grid in the second; and
/// the count or moon beside the clock in the taskbar.
fn centre(t: &Tokens, p: &Palette, blur: bool) -> String {
    let c = |name: &str| rgba(p.get(name));
    let panel = if blur { "frost-panel" } else { "solid-panel" };
    let edge = panel_edge(blur);
    let pshadow = panel_shadow(p, blur);
    let backdrop = if blur {
        format!("backdrop-filter: blur({}px);", t.shell("blur"))
    } else {
        String::new()
    };
    let nc_inner_r = t.space("2").unwrap_or(8.0);
    format!(
        "
.nc-card {{ background: {panel_bg}; {backdrop} color: @alder-shell-ink; border-radius: {panel_r}px;
  border: 1px solid {edge};
  box-shadow: {pshadow}; }}
.nc-head {{ padding: {sp3}px {sp3}px {sp2}px {sp4}px; }}
.nc-title {{ font-size: {title}px; font-weight: 650; }}
.nc-pill {{ min-height: 30px; padding: 0 {sp3}px; border-radius: {control_r}px; background: none; border: none;
  box-shadow: none; color: @alder-ink-2; font-size: {body}px; font-weight: 520; }}
.nc-pill:hover {{ background: @alder-fill-2; }}
.nc-pill:checked {{ background: @alder-accent-soft; color: @alder-accent-text; }}
.nc-pill:disabled {{ opacity: 0.45; }}
button.nc-pill:last-child {{ background: @alder-fill-2; color: @alder-ink; font-weight: 600; }}
.nc-list {{ padding: 0 {sp2}px {sp2}px {sp2}px; }}
.nc-empty {{ color: @alder-ink-3; padding: 28px 0; }}
.nc-group {{ background: @alder-fill-1; border-radius: {nc_inner_r}px; box-shadow: inset 0 0 0 1px @alder-hairline;
  padding: {sp2}px {sp3}px {sp3}px {sp3}px; }}
.nc-ghead {{ min-height: 28px; }}
.nc-app {{ font-size: {small}px; font-weight: 560; color: @alder-ink-2; }}
.nc-age {{ font-size: {small}px; color: @alder-ink-3; }}
.nc-item {{ padding-top: {sp1}px; }}
.nc-ititle {{ font-size: {body_lg}px; font-weight: 620; }}
.nc-ibody {{ color: @alder-ink-2; font-size: {body}px; }}
.nc-x {{ opacity: 0; min-width: 0; min-height: 0; padding: 2px; border-radius: {chip_r}px; background: none;
  border: none; box-shadow: none; color: @alder-ink-3; }}
.nc-item:hover .nc-x, .nc-quiet:hover .nc-x, .nc-x:focus {{ opacity: 1; }}
.nc-x:hover {{ background: @alder-fill-2; }}
.nc-action {{ background: @alder-fill-2; color: @alder-ink; border: none; box-shadow: none; min-height: 0;
  border-radius: {control_r}px; padding: 5px {sp3}px; font-size: {small}px; font-weight: 600; }}
.nc-action:hover {{ background: @alder-fill-3; }}
.nc-action.primary {{ background: @alder-accent; color: @alder-accent-ink; }}
entry.nc-reply {{ min-height: 30px; border-radius: {pill}px; background: @alder-fill-2; border: none;
  box-shadow: none; padding: 0 {sp3}px; color: @alder-ink; }}
.nc-send {{ min-width: 30px; min-height: 30px; padding: 0; border-radius: {pill}px; background: @alder-fill-2;
  border: none; box-shadow: none; color: @alder-ink-2; }}
.nc-quiet {{ min-height: 30px; }}
.nc-qtitle {{ font-size: {body}px; font-weight: 600; }}
.nc-qbody {{ font-size: {body}px; color: @alder-ink-3; margin-left: 4px; }}
.nc-foot {{ min-height: 40px; padding: 0 {sp2}px 0 {sp3}px; }}
.nc-link {{ background: none; border: none; box-shadow: none; min-height: 30px; padding: 0 {sp2}px;
  border-radius: {control_r}px; color: @alder-ink-2; font-size: {small}px; font-weight: 520; }}
.nc-link:hover {{ background: @alder-fill-2; }}

.nc-cal {{ padding: {sp4}px {sp4}px {sp3}px {sp4}px; }}
.nc-day {{ font-size: {heading}px; font-weight: 650; padding-bottom: {sp3}px; font-variation-settings: \"opsz\" 28; }}
.nc-monthname {{ font-size: {body_lg}px; font-weight: 560; }}
.nc-nav {{ min-width: 28px; min-height: 28px; padding: 0; background: none; border: none; box-shadow: none;
  border-radius: {control_r}px; color: @alder-ink-2; }}
.nc-nav:hover {{ background: @alder-fill-2; }}
.nc-grid {{ padding-top: {sp2}px; }}
.nc-dow {{ font-size: {small}px; color: @alder-ink-3; min-height: 26px; }}
.nc-d {{ min-width: 32px; min-height: 32px; border-radius: {pill}px; font-size: {body_lg}px;
  font-variant-numeric: tabular-nums; font-feature-settings: \"cv11\", \"ss03\", \"calt\", \"tnum\"; }}
.nc-d.out {{ color: @alder-ink-3; opacity: 0.6; }}
.nc-d.today {{ background: @alder-accent; color: @alder-accent-ink; font-weight: 650; }}

/* Beside the clock: the unread count, or the moon while do not disturb is on. */
window.alder-bar .clock-btn {{ padding: 0 {sp1}px; border-radius: {tile_r}px; min-height: 40px; }}
window.alder-bar .clock-btn.pressed {{ background: @alder-fill-2; box-shadow: inset 0 0 0 1px @alder-hairline; }}
window.alder-bar .clock-btn .count {{ min-width: 18px; min-height: 18px; padding: 0 5px; border-radius: {pill}px;
  background: @alder-accent; color: @alder-accent-ink; font-size: {caption}px; font-weight: 700; margin-left: {sp2}px;
  font-variant-numeric: tabular-nums; font-feature-settings: \"cv11\", \"ss03\", \"calt\", \"tnum\"; }}
window.alder-bar .clock-btn .moon {{ color: @alder-ink-2; margin-left: {sp2}px; }}
",
        panel_bg = c(panel),
        panel_r = t.radius("panel"),
        control_r = t.radius("control"),
        chip_r = t.radius("chip"),
        tile_r = t.radius("tile"),
        pill = t.radius("pill"),
        sp1 = t.space("1").unwrap_or(0.0),
        sp2 = t.space("2").unwrap_or(0.0),
        sp3 = t.space("3").unwrap_or(0.0),
        sp4 = t.space("4").unwrap_or(0.0),
        small = t.type_size("small"),
        caption = t.type_size("caption"),
        body = t.type_size("body"),
        body_lg = t.type_size("body-lg"),
        title = t.type_size("title"),
        heading = t.type_size("heading"),
    )
}

/// The launcher: the centred panel and the full-screen grid (`04-launcher.png`, `04b-...`).
fn launcher(t: &Tokens, p: &Palette, blur: bool) -> String {
    let c = |name: &str| rgba(p.get(name));
    let panel = if blur { "frost-panel" } else { "solid-panel" };
    let edge = panel_edge(blur);
    let backdrop = if blur {
        format!("backdrop-filter: blur({}px);", t.shell("blur"))
    } else {
        String::new()
    };
    let dark = crate::colour::luminance(p.get("paper")) < 0.5;
    let ring = rgba_alpha(p, "shadow", if dark { 0.42 } else { 0.14 });
    let shadow = rgba_alpha(p, "shadow", 0.5);
    let shadow_soft = rgba_alpha(p, "shadow", 0.25);
    let lpanel_shadow = if blur {
        format!("0 0 0 1px {ring}, 0 40px 100px -20px {shadow}, 0 12px 30px -10px {shadow_soft}")
    } else {
        format!("0 40px 100px -20px {shadow}, 0 12px 30px -10px {shadow_soft}")
    };
    format!(
        "
/* The centred launcher: a subtle dim scrim over the desk (no full-screen blur), one frosted panel, radius sheet. */
.lveil {{ background: {veil}; }}
.lpanel {{ background: {panel_bg}; {backdrop} color: @alder-shell-ink; border-radius: {sheet}px;
  border: 1px solid {edge};
  box-shadow: {lpanel_shadow}; }}
.lpanel .lq {{ min-height: 64px; padding: 0 22px; }}
.lpanel .lq image {{ color: @alder-ink; }}
.lpanel entry.lq-entry {{ background: none; border: none; box-shadow: none; outline: none; padding: 0;
  min-height: 0; font-size: 19px; font-variation-settings: \"opsz\" 28; color: @alder-ink; caret-color: @alder-accent; }}
.lpanel entry.lq-entry text {{ color: @alder-ink; }}
.lpanel .chips {{ padding: 0 18px 14px 18px; }}
.chip {{ min-height: 28px; padding: 0 12px; border-radius: {pill}px; background: @alder-fill-1;
  box-shadow: inset 0 0 0 1px @alder-hairline; border: none; font-size: 12.5px; font-weight: 540;
  color: @alder-ink-2; }}
.chip.on {{ background: @alder-ink; color: @alder-paper; box-shadow: none; }}
.keycap {{ background: @alder-fill-2; color: @alder-ink-2; border-radius: {chip_r}px; padding: 1px 6px;
  font-size: {small}px; font-weight: 560; box-shadow: inset 0 0 0 1px @alder-hairline; }}
.lpanel .results {{ padding-bottom: 8px; }}
.lpanel .sec {{ padding: 14px 22px 6px 22px; font-size: 11px; font-weight: 680; letter-spacing: 0.07em; color: @alder-ink-2; }}
.lpanel .res {{ margin: 0 10px; min-height: 46px; border-radius: 12px; padding: 0 12px; }}
.lpanel .res.on {{ background: @alder-fill-2; box-shadow: inset 0 0 0 1px @alder-hairline; }}
.lpanel .res .ic {{ background: @alder-fill-2; border-radius: 8px; color: @alder-ink-2; }}
.lpanel .res .name {{ font-weight: 560; font-size: {body_lg}px; }}
.lpanel .res .detail {{ color: @alder-ink-2; font-size: 12.5px; margin-left: 4px; }}
.lpanel .res .where {{ color: @alder-ink-2; font-size: {small}px; }}
.lpanel .home-pins {{ padding: 4px 10px 8px 10px; }}
.lpanel .home-tile {{ padding: 10px 4px 8px 4px; border-radius: 12px; }}
.lpanel .home-tile.on {{ background: @alder-fill-2; box-shadow: inset 0 0 0 1px @alder-hairline; }}
.lpanel .home-tile image {{ -gtk-icon-shadow: 0 3px 5px {icon_shadow}; }}
.lpanel .home-tile label {{ font-size: 12.5px; font-weight: 500; }}
.lpanel .all-apps {{ color: @alder-ink-2; font-size: 12.5px; padding: 0 22px 0 0; margin-top: 8px; }}
.lpanel .empty {{ color: @alder-ink-3; padding: 22px; }}
.lpanel .lfoot {{ min-height: 44px; padding: 0 18px; border-top: 1px solid @alder-hairline;
  background: @alder-fill-1; color: @alder-ink-2; font-size: {small}px; }}

/* The full-screen grid: white on the dimmed wallpaper when blur is on, or a nearly opaque
   backdrop when blur is off so underlying windows do not bleed through. Full-screen blur
   stays exclusively here. */
.fsveil {{ background: {fs_veil}; {backdrop} padding: 72px 0 0 0; color: {fs_ink}; }}
.fsveil entry.fs-entry {{ min-height: 56px; border-radius: {pill}px; background: {fs_fill};
  box-shadow: inset 0 0 0 1px {fs_edge}; border: none; padding: 0 22px; font-size: {body_lg}px;
  color: {fs_ink}; caret-color: {fs_ink}; }}
.fsveil entry.fs-entry text {{ color: {fs_ink}; }}
.fsveil .fs-chips .chip {{ background: none; box-shadow: none; color: {fs_ink_2}; font-size: 13px; }}
.fsveil .fs-chips .chip.on {{ background: {fs_fill_on}; color: {fs_ink}; box-shadow: inset 0 0 0 1px {fs_edge}; }}
.fsveil flowbox flowboxchild {{ padding: 0; border-radius: 14px; }}
.fsveil flowbox flowboxchild:hover {{ background: {fs_fill}; }}
.fsveil .tile {{ min-width: {cell_w}px; min-height: {cell_min_h}px; padding-top: 14px; }}
.fsveil entry.fs-entry:focus-within {{ outline: none; box-shadow: inset 0 0 0 1px {fs_edge}; }}
.fsveil entry.fs-entry image {{ -gtk-icon-size: 18px; margin-right: 8px; color: {fs_ink_2}; }}
.fsveil .tile > label {{ color: {fs_ink}; font-size: 13.5px; font-weight: 520; }}
.fsveil flowboxchild.on {{ background: {fs_fill_on}; border-radius: 14px; box-shadow: inset 0 0 0 1px {fs_edge}; }}
.fsveil .tile .alder-mono {{ margin: 0 -{sp1}px -{sp1}px 0;
  box-shadow: 0 0 0 2px {fs_ink}, 0 2px 5px {icon_shadow}; }}
.fsveil .tile-icon {{ -gtk-icon-shadow: 0 3px 5px {icon_shadow}; }}

/* The taskbar's launcher buttons: the mark and the grid button, pressed while their surface is open. */
window.alder-bar .tb-btn.pressed {{ background: @alder-fill-2; box-shadow: inset 0 0 0 1px @alder-hairline; }}
",
        veil = rgba_alpha(&t.light, "shadow", 0.14),
        fs_veil = rgba_alpha(p, "shadow", if blur { 0.58 } else { 0.94 }),
        cell_w = t.shell("grid-cell-width"),
        // The mock's cell is its height with the padding in it; GTK adds the padding to the minimum.
        cell_min_h = t.shell("grid-cell-height") - 14.0,
        sp1 = t.space("1").unwrap_or(0.0),
        panel_bg = c(panel),
        sheet = t.radius("sheet"),
        pill = t.radius("pill"),
        chip_r = t.radius("chip"),
        small = t.type_size("small"),
        body_lg = t.type_size("body-lg"),
        // The grid sits on a dark veil in either scheme: its text is the dark palette's ink.
        fs_ink = rgba(t.dark.get("ink")),
        fs_ink_2 = rgba(t.dark.get("ink-2")),
        fs_fill = rgba(t.dark.get("fill-2")),
        fs_fill_on = rgba(t.dark.get("fill-3")),
        fs_edge = rgba(t.dark.get("hairline-strong")),
        icon_shadow = rgba_alpha(p, "shadow", 0.2),
    )
}

fn rgba_alpha(p: &Palette, name: &str, factor: f32) -> String {
    rgba(p.get(name).faded(factor))
}

/// The tray chevron and its popover: icons from status-notifier apps, one small frosted card.
fn tray(t: &Tokens, p: &Palette, blur: bool) -> String {
    let c = |name: &str| rgba(p.get(name));
    let panel = if blur { "frost-panel" } else { "solid-panel" };
    let edge = panel_edge(blur);
    let pshadow = panel_shadow(p, blur);
    let backdrop = if blur {
        format!("backdrop-filter: blur({}px);", t.shell("blur"))
    } else {
        String::new()
    };
    format!(
        "
window.alder-bar .tray-chevron {{ min-width: 26px; padding: 0; border-radius: {tile_r}px; min-height: 40px; }}
window.alder-bar .tray-chevron image {{ color: @alder-ink-2; }}
window.alder-bar .tray-chevron.attn image {{ color: @alder-accent; }}
popover.tray-pop > contents {{ background: {panel_bg}; {backdrop} color: @alder-shell-ink; border-radius: {panel_r}px;
  border: 1px solid {edge}; box-shadow: {pshadow}; padding: 6px; }}
popover.tray-pop .tray-item {{ min-width: 36px; min-height: 36px; padding: 0; background: none; border: none;
  box-shadow: none; border-radius: {tile_r}px; }}
popover.tray-pop .tray-item:hover {{ background: @alder-fill-2; }}
popover.task-menu > contents {{ background: {panel_bg}; {backdrop} color: @alder-shell-ink; border-radius: {card_r}px;
  border: 1px solid {edge}; box-shadow: {pshadow}; padding: 5px; }}
popover.task-menu button {{ min-height: 30px; padding: 0 {sp3}px; border-radius: {chip_r}px; border: none;
  background: none; box-shadow: none; color: @alder-shell-ink; }}
popover.task-menu button label {{ color: @alder-shell-ink; }}
popover.task-menu button:hover {{ background: @alder-fill-2; }}
popover.task-menu button:disabled label {{ opacity: 0.6; }}
popover.task-menu .task-menu-head {{ color: @alder-shell-ink; opacity: 0.6; font-weight: 600; padding: {sp2}px {sp3}px; }}
popover.task-menu separator {{ background: @alder-shell-ink; opacity: 0.22; min-height: 1px; margin: 4px 0; }}
popover.qs-menu modelbutton {{ min-height: 30px; padding: 0 {sp3}px; border-radius: {chip_r}px; color: @alder-ink; }}
popover.qs-menu modelbutton:hover {{ background: @alder-fill-2; }}
popover.qs-menu modelbutton:disabled {{ color: @alder-ink-3; }}
popover.qs-menu separator {{ background: @alder-hairline; min-height: 1px; margin: 4px 0; }}
",
        panel_bg = c(panel),
        panel_r = t.radius("panel"),
        card_r = t.radius("card"),
        tile_r = t.radius("tile"),
        chip_r = t.radius("chip"),
        sp2 = t.space("2").unwrap_or(0.0),
        sp3 = t.space("3").unwrap_or(0.0),
    )
}

/// The hover cards over a taskbar icon (`03-taskbar.png`, `02-desktop-light.png`): a frosted tray
/// of cards with concentric radii (18px outer, 8px pad, 10px card, 6px card pad, 4px thumb).
fn previews(t: &Tokens, p: &Palette, blur: bool) -> String {
    let c = |name: &str| rgba(p.get(name));
    let panel = if blur { "frost-panel" } else { "solid-panel" };
    let edge = panel_edge(blur);
    let pshadow = panel_shadow(p, blur);
    let backdrop = if blur {
        format!("backdrop-filter: blur({}px);", t.shell("blur"))
    } else {
        String::new()
    };
    let card_w = t.shell("preview-card");
    let preview_r = t.radius("tile") + t.space("2").unwrap_or(8.0);
    format!(
        "
popover.preview-pop > contents {{ background: {panel_bg}; {backdrop} color: @alder-shell-ink; border-radius: {preview_r}px;
  border: 1px solid {edge}; box-shadow: {pshadow};
  padding: {sp2}px; }}
.preview-card {{ min-width: {card_w}px; padding: 6px; border-radius: {tile_r}px; }}
.preview-card:hover {{ background: @alder-fill-2; }}
.preview-card.focus {{ box-shadow: inset 0 0 0 1px @alder-hairline; }}
.preview-card .pv-title {{ font-size: {body}px; font-weight: 560; }}
.preview-card .pv-close {{ opacity: 0; min-width: 0; min-height: 0; padding: 3px; border-radius: {chip_r}px;
  background: none; border: none; box-shadow: none; color: @alder-ink-2; }}
.preview-card:hover .pv-close {{ opacity: 1; background: @alder-fill-2; }}
.preview-card .pv-thumb {{ min-height: {thumb_h}px; border-radius: {sp1}px; background: @alder-fill-1;
  box-shadow: inset 0 0 0 1px @alder-hairline; }}
.preview-card .pv-thumb picture {{ border-radius: {sp1}px; }}
.preview-card .pv-foot {{ font-size: {small}px; color: @alder-ink-3; }}
",
        panel_bg = c(panel),
        tile_r = t.radius("tile"),
        chip_r = t.radius("chip"),
        sp1 = t.space("1").unwrap_or(0.0),
        sp2 = t.space("2").unwrap_or(0.0),
        body = t.type_size("body"),
        small = t.type_size("small"),
        thumb_h = (card_w * 0.625).round(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{composite, contrast};

    // The mocks' soft shadow (03, 04): taskbar, pinned row and grid each declare it.
    #[test]
    fn app_icons_cast_the_mocks_shadow() {
        let t = Tokens::load().unwrap();
        let css = shell_stylesheet(&t, &t.light, false);
        for selector in [
            "window.alder-bar .task .app-icon",
            ".lpanel .home-tile image",
            ".fsveil .tile-icon",
        ] {
            let prefix = format!("{selector} {{");
            let rule = css.lines().find(|line| line.starts_with(&prefix)).unwrap();
            assert!(rule.contains("-gtk-icon-shadow: "), "{rule}");
        }
    }

    #[test]
    fn launcher_result_headings_details_and_actions_use_the_second_ink() {
        let t = Tokens::load().unwrap();
        for p in [&t.light, &t.dark] {
            let ink = p.get("ink-2");
            for (blur, panel) in [(false, "solid-panel"), (true, "frost-panel")] {
                let css = shell_stylesheet(&t, p, blur);
                assert!(css.contains(&format!("@define-color alder-ink-2 {};", rgba(ink))));
                assert!(css.contains(&format!(".lpanel {{ background: {};", rgba(p.get(panel)))));
                assert!(css.contains(".lpanel .res.on { background: @alder-fill-2;"));
                for selector in [
                    ".lpanel .sec",
                    ".lpanel .res .detail",
                    ".lpanel .res .where",
                ] {
                    let prefix = format!("{selector} {{");
                    let rule = css.lines().find(|line| line.starts_with(&prefix)).unwrap();
                    assert!(rule.contains("color: @alder-ink-2;"), "{rule}");
                }
            }
            // The opaque fallback has a fixed backing. Frost also depends on the desk behind it.
            let panel = p.get("solid-panel");
            for bg in [panel, composite(p.get("fill-2"), panel)] {
                assert!(contrast(ink, bg) >= 4.5, "{ink:?} on {bg:?}");
            }
        }
    }
}
