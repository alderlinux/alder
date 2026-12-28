//! The kit's widget stylesheet. Every colour, radius, size and gap is a token (`tokens.json`:
//! `color`, `radius`, `type.scale`, `app`); the only numbers written here are font weights, which
//! the tokens do not hold, and a one-pixel hairline.

use alder_tokens::{Palette, Tokens};

use crate::colour::rgba;

/// Substitutes `$name` placeholders so the CSS reads like CSS.
fn fill(template: &str, values: &[(&str, String)]) -> String {
    let mut out = template.to_owned();
    // Longest names first so `$row-height` is not eaten by `$row`.
    let mut sorted: Vec<_> = values.iter().collect();
    sorted.sort_by_key(|(k, _)| std::cmp::Reverse(k.len()));
    for (k, v) in sorted {
        out = out.replace(&format!("${k}"), v);
    }
    out
}

/// The opacity of the card shadow's soft edge (`elevation.card`: `#0F1A140F`).
const CARD_SHADOW: f32 = 0.06;

/// `letter-spacing: .04em` of `.side h6` in `base.css`, in em.
const CAPTION_TRACKING_EM: f32 = 0.04;

fn px(v: f32) -> String {
    format!("{v}px")
}

pub(crate) fn build(t: &Tokens, p: &Palette) -> String {
    let dark = crate::colour::luminance(p.get("paper")) < 0.5;
    let grove = t.grove_palette(dark);
    let mut s = String::new();
    let mut dyes: Vec<&str> = grove.names().collect();
    dyes.sort_unstable();
    for name in dyes {
        s.push_str(&format!(
            "@define-color alder-grove-{name} {};\n",
            rgba(grove.get(name))
        ));
    }
    let app_shadow = if dark {
        format!(
            "inset 0 1px 0 {}, inset 0 0 0 1px {}, 0 0 0 1px {}",
            rgba(t.light.get("knob").faded(0.095)),
            rgba(t.light.get("knob").faded(0.05)),
            rgba(p.get("shadow").faded(0.58)),
        )
    } else {
        format!("0 0 0 1px {}", rgba(p.get("hairline")))
    };
    let mono_ink = if dark {
        rgba(t.dark.get("paper-sunken"))
    } else {
        rgba(t.light.get("paper-raised"))
    };
    let a = |n: &str| px(t.app(n).unwrap_or(0.0));
    let vals: Vec<(&str, String)> = vec![
        ("sidebar-width", a("sidebar-width")),
        ("sidebar-pad", a("sidebar-pad")),
        ("row-height", a("row-height")),
        ("row-gap", a("row-gap")),
        ("row-pad", a("row-pad")),
        ("row-icon-gap", a("row-icon-gap")),
        ("caption-pad-top", a("caption-pad-top")),
        ("caption-pad-bottom", a("caption-pad-bottom")),
        ("header-height", a("header-height")),
        ("header-pad-start", a("header-pad-start")),
        ("header-pad-end", a("header-pad-end")),
        ("header-gap", a("header-gap")),
        ("tool", a("tool")),
        ("window-control-gap", a("window-control-gap")),
        ("window-control", a("window-control")),
        ("pathbar-height", a("pathbar-height")),
        ("pathbar-crumb-height", a("pathbar-crumb-height")),
        ("meter-height", a("meter-height")),
        ("meter-width", a("meter-width")),
        ("seg-height", a("seg-height")),
        ("seg-gap", a("seg-gap")),
        ("table-head-height", a("table-head-height")),
        ("table-pad-start", a("table-pad-start")),
        ("table-pad-end", a("table-pad-end")),
        ("table-name-inset", a("table-name-inset")),
        ("usage-row-height", a("usage-row-height")),
        ("usage-row-pad-v", a("usage-row-pad-v")),
        ("usage-child-height", a("usage-child-height")),
        ("usage-child-inset", a("usage-child-inset")),
        ("usage-gap", a("usage-gap")),
        ("usage-col-width", a("usage-col-width")),
        ("usage-chev", a("usage-chev")),
        ("key-height", a("key-height")),
        ("key-pad", a("key-pad")),
        ("key-radius", a("key-radius")),
        ("key-gap", a("key-gap")),
        ("pal-width", a("pal-width")),
        ("pal-field-height", a("pal-field-height")),
        ("pal-field-pad", a("pal-field-pad")),
        ("pal-pad", a("pal-pad")),
        ("pal-row-height", a("pal-row-height")),
        ("pal-row-pad-v", a("pal-row-pad-v")),
        ("pal-row-pad-h", a("pal-row-pad-h")),
        ("pal-row-radius", a("pal-row-radius")),
        ("pal-row-gap", a("pal-row-gap")),
        ("pal-foot-height", a("pal-foot-height")),
        ("pal-foot-gap", a("pal-foot-gap")),
        ("core-height", a("core-height")),
        ("core-pad-top", a("core-pad-top")),
        ("core-pad-h", a("core-pad-h")),
        ("core-gap", a("core-gap")),
        ("dlg-width", a("dlg-width")),
        ("dlg-head-height", a("dlg-head-height")),
        ("dlg-pad", a("dlg-pad")),
        ("dlg-body-top", a("dlg-body-top")),
        ("dlg-body-bottom", a("dlg-body-bottom")),
        ("dlg-act-top", a("dlg-act-top")),
        ("dlg-act-bottom", a("dlg-act-bottom")),
        ("dlg-btn-height", a("dlg-btn-height")),
        ("dlg-btn-pad", a("dlg-btn-pad")),
        ("dlg-side-pad", a("dlg-side-pad")),
        ("ring-size", a("ring-size")),
        ("ring-dot", a("ring-dot")),
        ("pop-width", a("pop-width")),
        ("pop-pad", a("pop-pad")),
        ("ow-width", a("ow-width")),
        ("mono", a("mono")),
        ("mono-ink", mono_ink),
        ("app-shadow", app_shadow),
        ("mono-md", a("mono-md")),
        ("mono-lg", a("mono-lg")),
        ("mono-xl", a("mono-xl")),
        ("r-tile", px(t.radius("tile"))),
        ("mono-font", a("mono-font")),
        ("mono-sm-font", a("mono-sm-font")),
        ("empty-icon", a("empty-icon")),
        ("mono-sm", a("mono-sm")),
        ("mono-radius", a("mono-radius")),
        ("chip-height", a("chip-height")),
        ("chip-pad-start", a("chip-pad-start")),
        ("chip-pad-end", a("chip-pad-end")),
        ("chip-gap", a("chip-gap")),
        ("pill-height", a("pill-height")),
        ("pill-pad-start", a("pill-pad-start")),
        ("pill-pad-end", a("pill-pad-end")),
        ("pill-gap", a("pill-gap")),
        ("pill-dot", a("pill-dot")),
        ("tag-height", a("tag-height")),
        ("tag-pad", a("tag-pad")),
        ("tag-gap", a("tag-gap")),
        ("empty-ring", a("empty-ring")),
        ("empty-ring-radius", a("empty-ring-radius")),
        ("empty-gap", a("empty-gap")),
        ("empty-text-max", a("empty-text-max")),
        ("banner-icon", a("banner-icon")),
        ("banner-pad-v", a("banner-pad-v")),
        ("banner-pad-start", a("banner-pad-start")),
        ("banner-pad-end", a("banner-pad-end")),
        ("banner-gap", a("banner-gap")),
        ("toast-pad-v", a("toast-pad-v")),
        ("toast-pad-h", a("toast-pad-h")),
        ("toast-gap", a("toast-gap")),
        ("button-height", a("button-height")),
        ("button-pad", a("button-pad")),
        ("r-window", px(t.radius("window"))),
        ("r-control", px(t.radius("control"))),
        ("r-chip", px(t.radius("chip"))),
        ("r-pill", px(t.radius("pill"))),
        ("fs-caption", px(t.type_size("caption"))),
        ("fs-small", px(t.type_size("small"))),
        ("fs-body", px(t.type_size("body"))),
        ("fs-body-lg", px(t.type_size("body-lg"))),
        ("fs-title", px(t.type_size("title"))),
        ("fs-heading", px(t.type_size("heading"))),
        (
            "caption-tracking",
            format!("{:.2}px", t.type_size("caption") * CAPTION_TRACKING_EM),
        ),
        ("paper-raised", rgba(p.get("paper-raised"))),
        ("ok-soft", rgba(p.get("ok-soft"))),
        ("ok-text", rgba(p.get("ok-text"))),
        ("warn-soft", rgba(p.get("warn-soft"))),
        ("warn-text", rgba(p.get("warn-text"))),
        ("danger-soft", rgba(p.get("danger-soft"))),
        ("danger-text", rgba(p.get("danger-text"))),
        ("info-soft", rgba(p.get("info-soft"))),
        ("info-text", rgba(p.get("info-text"))),
        ("r-card", px(t.radius("card"))),
        ("r-panel", px(t.radius("panel"))),
        (
            "card-shadow",
            format!(
                "0 0 0 1px {}, 0 1px 2px {}",
                rgba(p.get("hairline")),
                rgba(p.get("shadow").faded(CARD_SHADOW))
            ),
        ),
        (
            "motion-base",
            format!("{}ms", t.duration("base").map_or(0, |d| d.as_millis())),
        ),
        ("ink", rgba(p.get("ink"))),
        ("ink-2", rgba(p.get("ink-2"))),
        ("ink-3", rgba(p.get("ink-3"))),
        ("paper", rgba(p.get("paper"))),
        ("paper-side", rgba(p.get("paper-side"))),
        ("hairline", rgba(p.get("hairline"))),
        ("hairline-strong", rgba(p.get("hairline-strong"))),
        ("fill-1", rgba(p.get("fill-1"))),
        ("fill-2", rgba(p.get("fill-2"))),
        ("fill-3", rgba(p.get("fill-3"))),
        ("accent", rgba(p.get("accent"))),
        ("accent-soft", rgba(p.get("accent-soft"))),
        ("accent-border", rgba(p.get("accent-border"))),
        ("accent-text", rgba(p.get("accent-text"))),
        ("accent-ink", rgba(p.get("accent-ink"))),
        ("ok", rgba(p.get("ok"))),
        ("warn", rgba(p.get("warn"))),
        ("danger", rgba(p.get("danger"))),
        ("info", rgba(p.get("info"))),
        ("paper-sunken", rgba(p.get("paper-sunken"))),
        (
            "font-mono",
            t.font("mono").unwrap_or("monospace").to_owned(),
        ),
    ];
    s.push_str(&fill(TEMPLATE, &vals));
    s.push_str(&tints(t, p));
    s
}

/// The colour of a meter or a bar, by the classes `tone-*`, `dye-*` and `series-*`: a role from the
/// palette, a grove's dye, or a chart slot's colour in the appearance in use.
fn tints(t: &Tokens, p: &Palette) -> String {
    let dark = crate::colour::luminance(p.get("paper")) < 0.5;
    let mut colours: Vec<(String, String)> = vec![
        ("tone-neutral".to_owned(), rgba(p.get("ink-3"))),
        ("tone-ok".to_owned(), rgba(p.get("ok"))),
        ("tone-warn".to_owned(), rgba(p.get("warn"))),
        ("tone-danger".to_owned(), rgba(p.get("danger"))),
        ("tone-info".to_owned(), rgba(p.get("info"))),
        ("tone-accent".to_owned(), rgba(p.get("accent"))),
    ];
    let grove = t.grove_palette(dark);
    let mut dyes: Vec<&str> = grove.names().collect();
    dyes.sort_unstable();
    let card_shadow = format!(
        "0 0 0 1px {}, 0 1px 2px {}",
        rgba(p.get("hairline")),
        rgba(p.get("shadow").faded(CARD_SHADOW))
    );
    let mut out = String::new();
    for name in dyes {
        let colour = rgba(grove.get(name));
        out.push_str(&format!(
            ".alder-card.dye-{name} {{ box-shadow: inset 0 2px 0 {colour}, {card_shadow}; }}\n"
        ));
        colours.push((format!("dye-{name}"), colour));
    }
    for (name, c) in t.chart.in_order(dark) {
        colours.push((format!("series-{name}"), rgba(c)));
    }
    for (class, colour) in colours {
        out.push_str(&format!(
            "progressbar.{class} > trough > progress, .alder-seg.{class} {{ background-color: {colour}; background-image: none; }}\n"
        ));
    }
    out
}

/// The frame of an app window (`base.css`: `.win`, `.split`, `.side`, `.row`, `.head`, `.tool`,
/// `.wc`, `.pathbar`). `$name` is a token, filled by [`build`].
const TEMPLATE: &str = "
/* ---- the kit: app window frame, sidebar, header ---- */
.alder-app { background: $paper; color: $ink; border-radius: $r-window; box-shadow: $app-shadow; }
window.maximized .alder-app, window.tiled .alder-app, window.fullscreen .alder-app { border-radius: 0; box-shadow: none; }
.alder-main { background: $paper; color: $ink; }

.alder-side { background: $paper-side; min-width: $sidebar-width; padding: $sidebar-pad;
  border-right: 1px solid $hairline; }
.alder-side .alder-brand { min-height: $header-height; padding: 0 $sidebar-pad; }
.alder-side .alder-brand label { font-weight: 640; font-size: $fs-body-lg; }
.alder-side .alder-caption { font-size: $fs-caption; font-weight: 620; color: $ink-3; letter-spacing: $caption-tracking;
  padding: $caption-pad-top $row-pad $caption-pad-bottom $row-pad; }
.alder-side .alder-caption.first { padding-top: $sidebar-pad; }

button.alder-row { min-height: $row-height; padding: 0 $row-pad; margin-bottom: $row-gap; border-radius: $r-control;
  background: transparent; box-shadow: none; border: none; color: $ink; font-weight: 470; }
button.alder-row:hover { background: $fill-1; }
button.alder-row image.alder-icon { color: $ink-2; }
button.alder-row .alder-tail { color: $ink-3; font-size: $fs-small; font-weight: 400; }
button.alder-row.on { background: $accent-soft; color: $accent-text; font-weight: 600;
  box-shadow: inset 3px 0 0 $accent; }
button.alder-row.on image.alder-icon { color: $accent-text; }
button.alder-row.disabled { opacity: 0.5; }
button.alder-row:focus-visible, button.alder-tool:focus-visible, button.alder-crumb:focus-visible,
button.alder-wc:focus-visible, button.alder-btn:focus-visible { outline: 2px solid $accent; outline-offset: -2px; }
.alder-row .alder-badge { min-width: 18px; min-height: 18px; padding: 0 5px; border-radius: 9px;
  background: $fill-3; color: $ink-2; font-size: $fs-caption; font-weight: 620; }
.alder-row .alder-dot { min-width: 8px; min-height: 8px; border-radius: $r-pill; background: $ink-3; }
.alder-row .alder-dot.ok { background: $ok; }
.alder-row .alder-dot.warn { background: $warn; }
.alder-row .alder-dot.danger { background: $danger; }
.alder-row .alder-dot.info { background: $info; }
.alder-row .alder-dot.accent { background: $accent; }

.alder-header { min-height: $header-height; padding: 0 $header-pad-end 0 $header-pad-start; }
.alder-header .alder-title { font-weight: 620; font-size: $fs-body-lg; }
button.alder-tool { min-width: $tool; min-height: $tool; padding: 0; border-radius: $r-control; background: transparent;
  box-shadow: none; border: none; color: $ink-2; }
button.alder-tool:hover { background: $fill-1; }
button.alder-tool.on { background: $fill-2; color: $ink; }
button.alder-tool:disabled, button.alder-tool:disabled image { color: $ink-3; opacity: 1; filter: none; }
.alder-pathbar { min-height: $pathbar-height; border-radius: $r-control; background: $fill-2; padding: 0 4px 0 6px; }
button.alder-crumb { min-height: $pathbar-crumb-height; padding: 0 7px; border-radius: $r-chip; background: transparent;
  box-shadow: none; border: none; color: $ink-2; font-weight: 500; }
button.alder-crumb.cur { color: $ink; font-weight: 700; }
.alder-pathbar image.alder-sep { color: $ink-3; }
.alder-rule { min-width: 1px; min-height: 18px; background: $hairline-strong; margin: 0 4px; }
.alder-wcs { margin-left: 4px; }
button.alder-wc { min-width: $window-control; min-height: $window-control; padding: 0; border-radius: $r-chip;
  background: transparent; color: $ink-2; box-shadow: none; border: none; margin-left: $window-control-gap; }
button.alder-wc:hover { background: $fill-2; color: $ink; }
.alder-app:backdrop button.alder-wc { background: transparent; color: $ink-3; }

/* ---- monogram, chips, pills ---- */
.alder-mono { min-width: $mono; min-height: $mono; border-radius: $mono-radius; color: $mono-ink; font-weight: 680;
  font-size: $mono-font; box-shadow: inset 0 0 0 1px $hairline; }
.alder-mono.small { min-width: $mono-sm; min-height: $mono-sm; font-size: $mono-sm-font; }
.alder-mono.md { min-width: $mono-md; min-height: $mono-md; border-radius: $r-chip; font-size: $fs-small; }
.alder-mono.lg { min-width: $mono-lg; min-height: $mono-lg; border-radius: $r-tile; font-size: $fs-title; }
.alder-mono.xl { min-width: $mono-xl; min-height: $mono-xl; border-radius: $r-tile; font-size: $fs-heading; }
.alder-mono.ochre { background: @alder-grove-ochre; } .alder-mono.fen { background: @alder-grove-fen; }
.alder-mono.slate { background: @alder-grove-slate; } .alder-mono.clay { background: @alder-grove-clay; }
.alder-mono.moss { background: @alder-grove-moss; } .alder-mono.heather { background: @alder-grove-heather; }
.alder-chip { min-height: $chip-height; padding: 0 $chip-pad-end 0 $chip-pad-start; border-radius: $r-chip; background: $fill-2;
  color: $ink; font-size: $fs-small; font-weight: 580; }
.alder-chip .alder-mono { margin-right: $chip-gap; }
.alder-tag { min-height: $tag-height; padding: 0 $tag-pad; border-radius: $r-chip; background: $fill-2; color: $ink-2;
  font-size: $fs-caption; font-weight: 600; }
.alder-tag image { margin-right: $tag-gap; }
.alder-pill { min-height: $pill-height; padding: 0 $pill-pad-end 0 $pill-pad-start; border-radius: $r-pill; font-size: $fs-small;
  font-weight: 570; background: $fill-2; color: $ink-2; }
.alder-pill .alder-pdot { min-width: $pill-dot; min-height: $pill-dot; border-radius: $r-pill; background: $ink-3; margin-right: $pill-gap; }
.alder-pill.ok { background: $ok-soft; color: $ok-text; } .alder-pill.ok .alder-pdot { background: $ok; }
.alder-pill.warn { background: $warn-soft; color: $warn-text; } .alder-pill.warn .alder-pdot { background: $warn; }
.alder-pill.danger { background: $danger-soft; color: $danger-text; } .alder-pill.danger .alder-pdot { background: $danger; }
.alder-pill.info { background: $info-soft; color: $info-text; } .alder-pill.info .alder-pdot { background: $info; }
.alder-pill.accent { background: $accent-soft; color: $accent-text; } .alder-pill.accent .alder-pdot { background: $accent; }

/* ---- keycaps, command palette ---- */
/* The palette clips its children in code (`set_overflow`): GTK CSS has no `overflow`, see issue 725. */
.alder-key { min-height: $key-height; min-width: $key-height; padding: 0 $key-pad; border-radius: $key-radius; background: $fill-2;
  box-shadow: inset 0 0 0 1px $hairline; font-size: $fs-caption; font-weight: 600; color: $ink-2; }
.alder-pal { min-width: $pal-width; border-radius: $r-panel; background: $paper-raised; color: $ink; box-shadow: 0 0 0 1px $hairline-strong; }
.alder-pal entry.alder-pal-field { min-height: $pal-field-height; padding: 0 $pal-field-pad; font-size: $fs-heading; background: none;
  border: none; border-bottom: 1px solid $hairline; border-radius: 0; box-shadow: none; outline: none; color: $ink; }
.alder-pal .alder-pal-list { padding: $pal-pad; }
.alder-pal .alder-pcap { font-size: $fs-caption; font-weight: 620; color: $ink-3; letter-spacing: $caption-tracking;
  padding: $sidebar-pad $pal-row-pad-h $caption-pad-bottom $pal-row-pad-h; }
.alder-pal .alder-pi { min-height: $pal-row-height; padding: $pal-row-pad-v $pal-row-pad-h; border-radius: $pal-row-radius; }
.alder-pal .alder-pi.on { background: $accent-soft; }
.alder-pal .alder-pi.off { opacity: 0.5; }
.alder-pal .alder-pi .alder-ptitle { font-weight: 540; }
.alder-pal .alder-pi .alder-ptitle label.alder-mark, .alder-mark { color: $accent-text; font-weight: 680; }
.alder-pal .alder-pi .alder-psub { color: $ink-2; font-size: $fs-small; }
.alder-pal .alder-pfoot { min-height: $pal-foot-height; padding: 0 $pal-foot-gap; background: $paper-side; color: $ink-3;
  font-size: $fs-small; border-top: 1px solid $hairline; }
/* ---- core cards ---- */
.alder-core { min-height: $core-height; border-radius: $r-card; background: $paper-raised; box-shadow: inset 0 0 0 1px $hairline; }
.alder-core .alder-core-top { padding: $core-pad-top $core-pad-h 0 $core-pad-h; color: $ink-3; font-size: $fs-small; }
.alder-core .alder-core-load { color: $ink; font-weight: 600; font-size: $fs-body; }

/* ---- dialogs, job popover ---- */
.alder-dlg { min-width: $dlg-width; border-radius: $r-panel; background: $paper-raised; color: $ink; box-shadow: 0 0 0 1px $hairline-strong; }
.alder-dlg .alder-dh { min-height: $dlg-head-height; padding: 0 $dlg-pad; border-bottom: 1px solid $hairline; font-weight: 650; font-size: $fs-body-lg; }
.alder-dlg .alder-db { padding: $dlg-body-top $dlg-pad $dlg-body-bottom $dlg-pad; color: $ink-2; }
.alder-dlg .alder-da { padding: $dlg-act-top $dlg-pad $dlg-act-bottom $dlg-pad; }
.alder-dlg button.alder-btn { min-height: $dlg-btn-height; padding: 0 $dlg-btn-pad; }
.alder-dlg .alder-side-box { padding: $dlg-side-pad; border-radius: $r-control; background: $fill-1; box-shadow: inset 0 0 0 1px $hairline; }
.alder-dlg .alder-side-box.incoming { background: $accent-soft; }
.alder-dlg .alder-side-head { font-weight: 620; color: $ink; }
.alder-dlg .alder-side-detail { color: $ink-2; font-size: $fs-small; }
.alder-ring { min-width: $ring-size; min-height: $ring-size; color: $ink-3; }
.alder-ring.attention { color: $warn; }
.alder-pop { min-width: $pop-width; padding: $pop-pad; border-radius: $r-panel; background: $paper-raised; color: $ink; box-shadow: 0 0 0 1px $hairline-strong; }
.alder-pop .alder-pjob { font-weight: 560; }
.alder-pop .alder-pdetail { color: $ink-2; font-size: $fs-small; }
progressbar.alder-jobbar > trough { min-height: $meter-height; border-radius: $meter-height; background: $fill-2; border: none; box-shadow: none; background-image: none; }
progressbar.alder-jobbar > trough > progress { min-height: $meter-height; border-radius: $meter-height; background-color: $accent; background-image: none; border: none; }
progressbar.alder-jobbar.attention > trough > progress { background-color: $warn; }

/* ---- the Open in menu and the Open with dialog ---- */
.alder-menu { padding: $pal-pad; }
button.alder-mi { min-height: $row-height; padding: 0 $row-pad; border-radius: $r-control; background: transparent; color: $ink;
  box-shadow: none; border: none; font-weight: 470; }
button.alder-mi:hover { background: $fill-2; }
button.alder-mi:focus-visible, button.alder-li:focus-visible { outline: 2px solid $accent; outline-offset: -2px; }
button.alder-mi:disabled { color: $ink-3; }
button.alder-li { min-height: $pal-row-height; padding: $pal-row-pad-v $pal-row-pad-h; border-radius: $pal-row-radius; background: transparent;
  box-shadow: none; border: none; color: $ink; }
button.alder-li:hover { background: $fill-1; }
button.alder-li.on { background: $accent-soft; }
.alder-ow { min-width: $ow-width; }
.alder-ow .alder-ogh { font-size: $fs-caption; font-weight: 620; color: $ink-3; letter-spacing: $caption-tracking; }

/* ---- buttons, empty state, banner, toast ---- */
button.alder-btn { min-height: $button-height; padding: 0 $button-pad; border-radius: $r-control; background: $fill-2; color: $ink;
  box-shadow: none; border: none; font-weight: 560; }
button.alder-btn:hover { background: $fill-3; }
button.alder-btn.primary { background: $accent; color: $accent-ink; }
button.alder-btn.danger { background: $danger-soft; color: $danger-text; }
button.alder-btn.sm { min-height: $pathbar-crumb-height; padding: 0 $row-pad; }
button.alder-btn:focus-visible { outline: 2px solid $accent; outline-offset: 2px; }
button.alder-btn:disabled { opacity: 0.5; }
button.alder-btn image { margin-right: $tag-gap; }

.alder-empty .alder-ring { min-width: $empty-ring; min-height: $empty-ring; border-radius: $empty-ring-radius; background: $fill-2; color: $ink-2; }
.alder-empty .alder-ring image { -gtk-icon-size: $empty-icon; }
.alder-empty .alder-headline { font-size: $fs-heading; font-weight: 600; margin-top: $empty-gap; }
.alder-empty .alder-body { font-size: $fs-body-lg; color: $ink-2; margin-top: $sidebar-pad; }
.alder-empty .alder-acts { margin-top: $empty-gap; }

.alder-banner { padding: $banner-pad-v $banner-pad-end $banner-pad-v $banner-pad-start; border-bottom: 1px solid $hairline;
  background: $fill-1; color: $ink; }
.alder-banner .alder-bicon { min-width: $banner-icon; min-height: $banner-icon; border-radius: $r-control; background: $fill-2; color: $ink-2; }
.alder-banner .alder-btitle { font-weight: 620; }
.alder-banner .alder-bdetail { color: $ink-2; font-size: $fs-small; }
.alder-banner.ok { background: $ok-soft; } .alder-banner.ok .alder-bicon { background: $ok-soft; color: $ok-text; }
.alder-banner.warn { background: $warn-soft; } .alder-banner.warn .alder-bicon { background: $warn-soft; color: $warn-text; }
.alder-banner.danger { background: $danger-soft; } .alder-banner.danger .alder-bicon { background: $danger-soft; color: $danger-text; }
.alder-banner.info { background: $info-soft; } .alder-banner.info .alder-bicon { background: $info-soft; color: $info-text; }
.alder-banner.accent { background: $accent-soft; } .alder-banner.accent .alder-bicon { background: $accent-soft; color: $accent-text; }

/* ---- meters, usage rows, tables ---- */
progressbar.alder-meter > trough { min-height: $meter-height; min-width: $meter-width; border-radius: $meter-height; background: $fill-2; background-image: none; border: none; box-shadow: none; outline: none; }
progressbar.alder-meter > trough > progress { min-height: $meter-height; border-radius: $meter-height; background-image: none; border: none; box-shadow: none; }
.alder-segbar { min-height: $seg-height; border-radius: $seg-height; background: $fill-3; }
.alder-seg { min-height: $seg-height; border-radius: $seg-height; margin-right: $seg-gap; }
.alder-usage { min-height: $usage-row-height; padding: $usage-row-pad-v $table-pad-end $usage-row-pad-v $table-pad-start; }
.alder-usage.child { min-height: $usage-child-height; padding-left: $usage-child-inset; background: $paper-sunken; }
.alder-usage .alder-utitle { font-weight: 580; }
.alder-usage .alder-udetail { color: $ink-2; font-size: $fs-small; }
.alder-usage.child .alder-utitle { font-family: $font-mono; font-weight: 520; }
.alder-usage .alder-fig { font-weight: 520; }
.alder-usage .alder-fig.low { color: $ink-3; font-weight: 450; }
.alder-usage .alder-fig.high { font-weight: 650; }
.alder-usage .alder-figsub { color: $ink-3; font-size: $fs-caption; }
.alder-th { min-height: $table-head-height; padding: 0 $table-pad-end 0 $table-name-inset; }
button.alder-th-col { background: none; box-shadow: none; border: none; padding: 0; min-height: 0; font-size: $fs-caption;
  font-weight: 620; color: $ink-3; letter-spacing: $caption-tracking; }
button.alder-th-col.on { color: $ink; }
button.alder-th-col:focus-visible { outline: 2px solid $accent; outline-offset: 2px; }
listview.alder-rows { background: $paper; color: $ink; }
listview.alder-rows > row { padding: 0; border-top: 1px solid $hairline; background: transparent; }
listview.alder-rows > row:hover { background: $fill-1; }
listview.alder-rows > row:focus-visible { outline: 2px solid $accent; outline-offset: -2px; }
listview.alder-rows .selected { background: $accent-soft; box-shadow: inset 3px 0 0 $accent; }
button.alder-chev { background: none; box-shadow: none; border: none; padding: 0; min-width: $usage-chev; min-height: $usage-chev; color: $ink-3; }

.alder-toast { padding: $toast-pad-v $toast-pad-h; border-radius: $r-card; background: $paper-raised; color: $ink;
  box-shadow: $card-shadow; font-weight: 560; }
.alder-toast.danger { color: $danger-text; } .alder-toast.warn { color: $warn-text; } .alder-toast.ok { color: $ok-text; }

/* ---- shared cards, card lists, segmented controls, and tab bars (issue 1532, 1543) ---- */
.alder-card { background: $paper-raised; border-radius: $r-card; box-shadow: $card-shadow; }
.alder-card.accent-top { box-shadow: inset 0 2px 0 $accent, $card-shadow; }
.alder-card.focused { box-shadow: inset 3px 0 0 $accent, $card-shadow; }
.alder-card.accent-top.focused { box-shadow: inset 0 2px 0 $accent, inset 3px 0 0 $accent, $card-shadow; }
.alder-card-list { background: $paper-raised; border-radius: $r-card; box-shadow: $card-shadow; }
.alder-card-list > row { padding: 0 $dlg-pad; min-height: $header-height; }
.alder-card-list > row + row { border-top: 1px solid $hairline; }
.alder-card-list > row:hover { background: $fill-1; }

.alder-segmented { background: $fill-2; border-radius: $r-control; padding: 2px; }
.alder-segmented button { min-height: $pathbar-crumb-height; padding: 0 $row-pad; border-radius: $r-chip;
  background: transparent; box-shadow: none; border: none; color: $ink-2; font-size: $fs-small; font-weight: 560; }
.alder-segmented button:hover { color: $ink; }
.alder-segmented button.on, .alder-segmented button:checked { background: $paper-raised; color: $ink;
  font-weight: 620; box-shadow: $card-shadow; }

.alder-tabs { min-height: $row-height; }
.alder-tab { min-height: $row-height; border-radius: $r-control; padding: 0 2px; }
.alder-tab:hover { background: $fill-1; }
.alder-tab.current { background: $paper-raised; box-shadow: $card-shadow; }
button.alder-tab-focus { min-height: $row-height; padding: 0 $row-pad; background: transparent;
  box-shadow: none; border: none; color: $ink-2; font-size: $fs-small; font-weight: 500; }
.alder-tab.current button.alder-tab-focus { color: $ink; font-weight: 600; }
button.alder-tab-focus:focus-visible, button.alder-tab-close:focus-visible { outline: 2px solid $accent; outline-offset: -2px; }
.alder-tab-dot { min-width: 6px; min-height: 6px; border-radius: $r-pill; background: $accent; }
.alder-tab-dot.ok { background: $ok; }
.alder-tab-dot.warn { background: $warn; }
.alder-tab-dot.danger { background: $danger; }
.alder-tab-dot.info { background: $info; }
.alder-tab-divider { min-width: 1px; min-height: 16px; background: $hairline; margin: 6px 0; }
button.alder-tab-close { min-width: 22px; min-height: 22px; padding: 0; border-radius: $r-chip;
  background: transparent; box-shadow: none; border: none; color: $ink-3; }
button.alder-tab-close:hover { background: $fill-2; color: $ink; }
.alder-tab:not(.current):not(:hover):not(:focus-within) button.alder-tab-close { opacity: 0; }
";

#[cfg(test)]
mod tests {
    use crate::{Choice, Mode, Tokens, palette, shell_stylesheet};

    fn sheets() -> Vec<(Tokens, String)> {
        let t = Tokens::load().unwrap();
        let default = Choice::defaults(&t);
        [Mode::Light, Mode::Dark]
            .into_iter()
            .map(|m| {
                let p = palette(&t, m, &default).unwrap();
                let css = shell_stylesheet(&t, &p, false);
                (t.clone(), css)
            })
            .collect()
    }

    /// The frame's CSS carries the tokens' metrics and leaves no placeholder behind.
    #[test]
    fn the_widget_css_is_filled_from_tokens() {
        for (t, css) in sheets() {
            for (name, prop) in [
                ("sidebar-width", "min-width"),
                ("row-height", "min-height"),
                ("header-height", "min-height"),
            ] {
                let want = format!("{prop}: {}px", t.app(name).unwrap_or(0.0));
                assert!(css.contains(&want), "{want}");
            }
            let at = css.find("the kit: app window frame").unwrap();
            let frame = css.get(at..).unwrap();
            assert!(!frame.contains('$'), "an unfilled placeholder");
            assert!(!frame.contains('#'), "a hand-written colour");
        }
    }

    /// GTK's CSS parser rejects a property it does not know and warns on every app start (#725).
    /// `overflow` is the one the kit once used; clipping is `Widget::set_overflow`.
    #[test]
    fn the_widget_css_uses_no_property_gtk_lacks() {
        for (_, css) in sheets() {
            for line in css.lines() {
                assert!(
                    !line.contains("overflow:"),
                    "GTK has no `overflow` in CSS: {line}"
                );
            }
        }
    }

    /// A grove dye is a style of the monogram only: no other class uses it.
    #[test]
    fn a_dye_is_used_by_monograms_only() {
        for (_, css) in sheets() {
            for line in css
                .lines()
                .filter(|l| l.contains("@alder-grove-") && !l.starts_with("@define-color"))
            {
                assert!(line.trim_start().starts_with(".alder-mono"), "{line}");
            }
        }
    }

    #[test]
    fn grove_dyes_are_defined_for_every_dye() {
        for (t, css) in sheets() {
            for name in t.grove.names() {
                assert!(css.contains(&format!("@define-color alder-grove-{name} ")));
                assert!(css.contains(&format!(".alder-mono.{name} ")));
            }
        }
    }
}
