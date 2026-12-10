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
  background: {panel_bg};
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
    s
}

fn rgba_alpha(p: &Palette, name: &str, factor: f32) -> String {
    crate::rgba(p.get(name).faded(factor))
}
