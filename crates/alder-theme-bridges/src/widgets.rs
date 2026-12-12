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

/// `letter-spacing: .04em` of `.side h6` in `base.css`, in em.
const CAPTION_TRACKING_EM: f32 = 0.04;

fn px(v: f32) -> String {
    format!("{v}px")
}

pub(crate) fn build(t: &Tokens, p: &Palette) -> String {
    let mut s = String::new();
    let mut dyes: Vec<&str> = t.grove.names().collect();
    dyes.sort_unstable();
    for name in dyes {
        s.push_str(&format!(
            "@define-color alder-grove-{name} {};\n",
            rgba(t.grove.get(name))
        ));
    }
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
        ("r-window", px(t.radius("window"))),
        ("r-control", px(t.radius("control"))),
        ("r-chip", px(t.radius("chip"))),
        ("r-pill", px(t.radius("pill"))),
        ("fs-caption", px(t.type_size("caption"))),
        ("fs-small", px(t.type_size("small"))),
        ("fs-body", px(t.type_size("body"))),
        ("fs-body-lg", px(t.type_size("body-lg"))),
        (
            "caption-tracking",
            format!("{:.2}px", t.type_size("caption") * CAPTION_TRACKING_EM),
        ),
        ("paper-raised", rgba(p.get("paper-raised"))),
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
        ("accent-text", rgba(p.get("accent-text"))),
        ("accent-ink", rgba(p.get("accent-ink"))),
        ("ok", rgba(p.get("ok"))),
        ("warn", rgba(p.get("warn"))),
        ("danger", rgba(p.get("danger"))),
        ("info", rgba(p.get("info"))),
    ];
    s.push_str(&fill(TEMPLATE, &vals));
    s
}

/// The frame of an app window (`base.css`: `.win`, `.split`, `.side`, `.row`, `.head`, `.tool`,
/// `.wc`, `.pathbar`). `$name` is a token, filled by [`build`].
const TEMPLATE: &str = "
/* ---- the kit: app window frame, sidebar, header ---- */
.alder-app { background: $paper; color: $ink; border-radius: $r-window; }
.alder-app .alder-main { background: $paper; }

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
button.alder-row.on { background: $accent-soft; color: $accent-text; font-weight: 600; }
button.alder-row.on image.alder-icon { color: $accent-text; }
button.alder-row.disabled { opacity: 0.5; }
button.alder-row:focus-visible, button.alder-tool:focus-visible, button.alder-crumb:focus-visible,
button.alder-wc:focus-visible { outline: 2px solid $accent; outline-offset: -2px; }
.alder-row .alder-badge { min-width: 18px; min-height: 18px; padding: 0 5px; border-radius: 9px;
  background: $fill-3; color: $ink-2; font-size: $fs-caption; font-weight: 620; }
.alder-row .alder-dot { min-width: 8px; min-height: 8px; border-radius: $r-pill; background: $ink-3; }
.alder-row .alder-dot.ok { background: $ok; }
.alder-row .alder-dot.warn { background: $warn; }
.alder-row .alder-dot.danger { background: $danger; }
.alder-row .alder-dot.info { background: $info; }
.alder-row .alder-dot.accent { background: $accent; }

.alder-mono { min-width: 18px; min-height: 18px; border-radius: $r-chip; color: $paper-raised; font-weight: 700; font-size: $fs-caption; }
.alder-mono.ochre { background: @alder-grove-ochre; } .alder-mono.fen { background: @alder-grove-fen; }
.alder-mono.slate { background: @alder-grove-slate; } .alder-mono.clay { background: @alder-grove-clay; }
.alder-mono.moss { background: @alder-grove-moss; } .alder-mono.heather { background: @alder-grove-heather; }

.alder-header { min-height: $header-height; padding: 0 $header-pad-end 0 $header-pad-start; }
.alder-header .alder-title { font-weight: 620; font-size: $fs-body-lg; }
button.alder-tool { min-width: $tool; min-height: $tool; padding: 0; border-radius: $r-control; background: transparent;
  box-shadow: none; border: none; color: $ink-2; }
button.alder-tool:hover { background: $fill-1; }
button.alder-tool.on { background: $fill-2; color: $ink; }
button.alder-tool:disabled { color: $ink-3; opacity: 0.6; }
.alder-pathbar { min-height: $pathbar-height; border-radius: $r-control; background: $fill-2; padding: 0 4px 0 6px; }
button.alder-crumb { min-height: $pathbar-crumb-height; padding: 0 7px; border-radius: $r-chip; background: transparent;
  box-shadow: none; border: none; color: $ink-2; font-weight: 500; }
button.alder-crumb.cur { color: $ink; font-weight: 700; }
.alder-pathbar image.alder-sep { color: $ink-3; }
.alder-rule { min-width: 1px; min-height: 18px; background: $hairline-strong; margin: 0 4px; }
.alder-wcs { margin-left: 4px; }
button.alder-wc { min-width: $window-control; min-height: $window-control; padding: 0; border-radius: $r-pill;
  background: $fill-2; color: $ink; box-shadow: none; border: none; margin-left: $window-control-gap; }
.alder-app:backdrop button.alder-wc { background: $fill-1; color: $ink-3; }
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
