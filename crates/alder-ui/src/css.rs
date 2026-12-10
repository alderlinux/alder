//! The stylesheet text. Every value is a token: colours by name from the palette, radii, spacing,
//! type sizes and the font family from `tokens.json`.

use alder_tokens::{Palette, Tokens};

use crate::rgba;

pub(crate) fn build(t: &Tokens, p: &Palette, blur: bool) -> String {
    let c = |name: &str| rgba(p.get(name));
    let font = t.font("ui").unwrap_or("sans-serif");
    let mono = t.font("mono").unwrap_or("monospace");
    let (bar, panel) = if blur {
        ("frost-bar", "frost-panel")
    } else {
        ("solid-bar", "solid-panel")
    };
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
* {{ font-family: \"{font}\", sans-serif; font-size: {body}px; }}
.mono {{ font-family: \"{mono}\", monospace; }}

window.alder-surface {{ background: transparent; color: @alder-shell-ink; }}
/* The wallpaper's fallback while the picture loads or is missing: the paper, never black. */
window.alder-wallpaper {{ background: @alder-paper; }}

/* Toasts: the notification presenter. 372 wide, panel radius, 8 above the bar. */
.toast {{
  background: {panel_bg}; {backdrop}
  color: @alder-shell-ink;
  border-radius: {panel_r}px;
  border: 1px solid @alder-frost-edge;
  box-shadow: 0 1px 2px {shadow_soft}, 0 14px 44px -8px {shadow};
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
        shadow = rgba_alpha(p, "shadow", 0.34),
        shadow_soft = rgba_alpha(p, "shadow", 0.14),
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
  box-shadow: inset 0 1px 0 @alder-frost-edge, 0 -1px 0 {bar_line};
}}
window.alder-bar .tb {{ padding: 0 6px; }}
window.alder-bar button {{ background: none; border: none; box-shadow: none; padding: 0; min-height: 0; min-width: 0;
  color: @alder-ink-2; }}
window.alder-bar .tb-btn {{ min-height: 40px; border-radius: {tile_r}px; }}
window.alder-bar .tb-mark {{ min-width: 44px; min-height: 44px; }}
window.alder-bar .tb-btn:hover {{ background: @alder-fill-1; }}

/* The pager: the current desktop by name, the others as dots (filled has windows, ring is empty). */
window.alder-bar .pager {{ padding: 0 9px 0 5px; }}
window.alder-bar .pager .current {{ min-height: 26px; padding: 0 10px; border-radius: {sp2}px; background: @alder-fill-2;
  box-shadow: inset 0 0 0 1px @alder-hairline; font-weight: 560; font-size: {pager_fs}px; color: @alder-shell-ink; }}
window.alder-bar .pager .dot-btn {{ min-width: 14px; min-height: 26px; }}
window.alder-bar .pager .dot {{ min-width: 7px; min-height: 7px; border-radius: 9px; background: @alder-ink-3; opacity: 0.7; }}
window.alder-bar .pager .dot.vacant {{ background: none; box-shadow: inset 0 0 0 1.5px @alder-ink-3; opacity: 0.6; }}

/* One icon per app; windows of one app share it and show as marks under it. */
window.alder-bar .task {{ min-width: {item}px; min-height: {item}px; border-radius: {tile_r}px; }}
window.alder-bar .task:hover {{ background: @alder-fill-2; }}
window.alder-bar .task.focus {{ background: @alder-fill-2; box-shadow: inset 0 0 0 1px @alder-hairline; }}
window.alder-bar .task.attn {{ background: @alder-accent-soft; }}
window.alder-bar .task .app-icon {{ -gtk-icon-shadow: 0 1px 2px {icon_shadow}; }}
window.alder-bar .task .mark {{ min-width: 4px; min-height: 3px; border-radius: 3px; background: @alder-ink-3; }}
window.alder-bar .task .mark.only {{ min-width: 6px; }}
window.alder-bar .task.focus .mark, window.alder-bar .task.attn .mark {{ background: @alder-accent; }}
window.alder-bar .task .mark.wide {{ min-width: 16px; }}

/* The clock: time over date, right aligned. */
window.alder-bar .clock {{ padding: 0 10px 0 11px; }}
window.alder-bar .clock .t {{ font-size: {clock_t}px; font-weight: 620; font-feature-settings: \"tnum\"; }}
window.alder-bar .clock .d {{ font-size: {clock_d}px; font-weight: 450; color: @alder-ink-2; }}
",
        bar_bg = c(bar),
        bar_r = t.shell("bar-radius"),
        bar_line = rgba_alpha(p, "shadow", 0.09),
        tile_r = t.radius("tile"),
        sp2 = sp("2"),
        item = t.shell("bar-item"),
        icon_shadow = rgba_alpha(p, "shadow", 0.2),
        pager_fs = t.type_size("small"),
        clock_t = t.type_size("small"),
        clock_d = t.type_size("caption"),
    ));
    s
}

fn rgba_alpha(p: &Palette, name: &str, factor: f32) -> String {
    crate::rgba(p.get(name).faded(factor))
}
