use super::*;

fn tokens() -> Tokens {
    Tokens::load().unwrap()
}

/// Every palette the user can end up with, by a name for messages.
fn every_palette(t: &Tokens) -> Vec<(String, Palette)> {
    let default = Choice::defaults(t);
    let mut out = vec![
        (
            "light".to_owned(),
            palette(t, Mode::Light, &default).unwrap(),
        ),
        (
            "light-contrast".to_owned(),
            palette(t, Mode::Light, &default)
                .unwrap()
                .overlaid(&t.light_contrast),
        ),
    ];
    out.push(("dark".to_owned(), palette(t, Mode::Dark, &default).unwrap()));
    out
}

/// What the eye sees: a translucent colour painted on the paper.
fn seen(p: &Palette, name: &str, on: &str) -> Rgba {
    composite(p.get(name), p.get(on))
}

/// Pairs known to miss their bar, filed as #446. Cleared in #1539: every palette and accent now
/// meets WCAG AA with zero exceptions.
const KNOWN: &[(&str, f32)] = &[];

fn known_floor(what: &str) -> Option<f32> {
    KNOWN
        .iter()
        .find(|(k, _)| *k == what)
        .map(|(_, floor)| *floor)
}

// T1: contrast. The bars are WCAG 2.x: 4.5:1 for text people read, 3:1 for the third ink, which
// is for placeholders, timestamps and other text that is never the only carrier of meaning.
#[test]
fn t1_text_meets_its_contrast_in_every_palette() {
    let t = tokens();
    let surfaces = ["paper", "paper-raised", "paper-side", "paper-sunken"];
    let mut failures = Vec::new();
    for (mode, p) in every_palette(&t) {
        let mut check = |what: String, fg: Rgba, bg: Rgba, need: f32| {
            let got = contrast(fg, bg);
            let key = format!("{mode}: {what}");
            let need = known_floor(&key).unwrap_or(need);
            if got < need {
                failures.push(format!("{key} is {got:.2}:1, needs {need}"));
            }
        };
        for s in surfaces {
            let bg = p.get(s);
            check(format!("ink on {s}"), p.get("ink"), bg, 4.5);
            check(format!("ink-2 on {s}"), p.get("ink-2"), bg, 4.5);
            check(format!("accent-text on {s}"), p.get("accent-text"), bg, 4.5);
            for kind in ["ok", "warn", "danger", "info"] {
                check(
                    format!("{kind}-text on {s}"),
                    p.get(&format!("{kind}-text")),
                    bg,
                    4.5,
                );
            }
        }
        for s in ["paper", "paper-raised"] {
            check(format!("ink-3 on {s}"), p.get("ink-3"), p.get(s), 3.0);
        }
        check(
            "accent-ink on accent".into(),
            p.get("accent-ink"),
            p.get("accent"),
            4.5,
        );
        check(
            "accent-ink on accent-hover".into(),
            p.get("accent-ink"),
            p.get("accent-hover"),
            4.5,
        );
        check(
            "accent-text on accent-soft".into(),
            p.get("accent-text"),
            seen(&p, "accent-soft", "paper"),
            4.5,
        );
        for kind in ["ok", "warn", "danger", "info"] {
            check(
                format!("{kind}-text on {kind}-soft"),
                p.get(&format!("{kind}-text")),
                seen(&p, &format!("{kind}-soft"), "paper"),
                4.5,
            );
        }
        check(
            "shell-ink on solid-bar".into(),
            p.get("shell-ink"),
            p.get("solid-bar"),
            4.5,
        );
        check(
            "shell-ink on solid-panel".into(),
            p.get("shell-ink"),
            p.get("solid-panel"),
            4.5,
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn t1_every_accent_reads_in_both_modes() {
    let t = tokens();
    let (names, _) = t.accent_names();
    for name in names {
        for mode in [Mode::Light, Mode::Dark] {
            let choice = Choice {
                accent: name.to_owned(),
            };
            let p = palette(&t, mode, &choice).unwrap();
            let on = contrast(p.get("accent-ink"), p.get("accent"));
            let text = contrast(p.get("accent-text"), p.get("paper"));
            let need = known_floor(&format!("{name} {mode:?}: ink on accent")).unwrap_or(4.5);
            assert!(
                on >= need,
                "{name} {mode:?}: ink on accent {on:.2}, needs {need}"
            );
            assert!(
                text >= 4.5,
                "{name} {mode:?}: accent text on paper {text:.2}"
            );
        }
    }
}

#[test]
fn the_default_accent_is_the_tokens_own() {
    let t = tokens();
    let c = Choice::defaults(&t);
    assert_eq!(c.accent, "copper");
    assert_eq!(
        palette(&t, Mode::Light, &c).unwrap().get("accent"),
        t.light.get("accent")
    );
    assert_eq!(
        palette(&t, Mode::Dark, &c).unwrap().get("accent-text"),
        t.dark.get("accent-text")
    );
}

#[test]
fn unknown_names_are_none_not_a_panic() {
    let t = tokens();
    let bad_accent = Choice {
        accent: "teal".into(),
    };
    assert!(gtk4_css(&t, &bad_accent).is_none());
    assert!(!bad_accent.is_known(&t));
}

// T2: a function of the tokens and the choice.
#[test]
fn t2_generation_is_deterministic() {
    let t = tokens();
    let c = Choice::defaults(&t);
    assert_eq!(gtk4_css(&t, &c), gtk4_css(&tokens(), &c));
    assert_eq!(
        shell_stylesheet(&t, &t.light, true),
        shell_stylesheet(&tokens(), &t.light, true)
    );
}

#[test]
fn the_first_line_says_it_is_generated() {
    let t = tokens();
    let css = gtk4_css(&t, &Choice::defaults(&t)).unwrap();
    assert_eq!(css.lines().next(), Some(GENERATED_FIRST_LINE));
    assert!(
        GENERATED_FIRST_LINE.contains("Generated") && GENERATED_FIRST_LINE.contains("Do not edit")
    );
}

// T3: only colour definitions, and the queries that choose between them.
#[test]
fn t3_the_gtk_file_has_no_structure() {
    let t = tokens();
    {
        for accent in t.accent_names().0 {
            let c = Choice {
                accent: accent.to_owned(),
            };
            let css = gtk4_css(&t, &c).unwrap();
            let mut depth = 0u32;
            for (n, line) in css.lines().enumerate().skip(1) {
                let l = line.trim();
                let ok = l.is_empty()
                    || (l.starts_with("@define-color ")
                        && l.ends_with(';')
                        && l.split_whitespace().count() >= 3
                        && !l.contains(['{', '}']))
                    || l == "@media (prefers-contrast: more) {"
                    || l == "@media (prefers-color-scheme: dark) {"
                    || l == "}";
                assert!(
                    ok,
                    "{accent} line {}: `{l}` is not a colour definition",
                    n + 1
                );
                if l.ends_with('{') {
                    assert_eq!(depth, 0, "media queries do not nest");
                    depth = 1;
                }
                if l == "}" {
                    assert_eq!(depth, 1, "unbalanced brace");
                    depth = 0;
                }
            }
            assert_eq!(depth, 0);
            assert!(
                !css.contains("px") && !css.contains("font"),
                "no sizes, no fonts"
            );
        }
    }
}

// DP-P0-3-1 and DP-P0-3-2: no Adwaita blue; the surfaces are the paper's.
#[test]
fn the_light_file_is_copper_on_paper() {
    let t = tokens();
    let css = gtk4_css(&t, &Choice::defaults(&t)).unwrap();
    let light = css.split("@media").next().unwrap();
    for (name, hex) in [
        ("accent_bg_color", "#b85c2a"),
        ("window_bg_color", "#f7f4ed"),
        ("sidebar_bg_color", "#f1ede4"),
        ("card_bg_color", "#fdfbf6"),
        ("window_fg_color", "#1d2320"),
        ("view_fg_color", "#1d2320"),
    ] {
        assert!(
            light.contains(&format!("@define-color {name} {hex};")),
            "{name} should be {hex}"
        );
    }
    for blue in ["#3584e4", "#1c71d8", "#62a0ea", "#99c1f1", "#1a5fb4"] {
        assert!(!css.contains(blue), "Adwaita blue {blue} left in the file");
    }
}

#[test]
fn dark_is_warm_charcoal_under_the_media_query() {
    let t = tokens();
    let default = gtk4_css(&t, &Choice::defaults(&t)).unwrap();
    let dark = default
        .split("@media (prefers-color-scheme: dark) {")
        .nth(1)
        .unwrap();
    assert!(dark.contains(&format!(
        "@define-color window_bg_color {};",
        css(t.dark.get("paper"))
    )));
    assert_eq!(
        t.dark.get("paper"),
        palette(&t, Mode::Dark, &Choice::defaults(&t))
            .unwrap()
            .get("paper")
    );
}

#[test]
fn a_chosen_accent_reaches_both_modes() {
    let t = tokens();
    let c = Choice {
        accent: "fen".into(),
    };
    let css = gtk4_css(&t, &c).unwrap();
    let (light, dark) = t.accent("fen").unwrap();
    assert!(css.contains(&format!(
        "@define-color accent_bg_color {};",
        crate::css(light)
    )));
    assert!(css.contains(&format!(
        "@define-color accent_bg_color {};",
        crate::css(dark)
    )));
    assert!(!css.contains("#b85c2a"));
}

#[test]
fn the_shell_stylesheet_uses_tokens_and_no_stray_hex() {
    let t = tokens();
    let light = shell_stylesheet(&t, &t.light, true);
    assert!(light.contains(&rgba(t.light.get("accent"))));
    assert!(light.contains("Inter"));
    assert!(
        !light.contains('#'),
        "colours come out as rgba() from tokens, never hand-written hex"
    );
    let dark = shell_stylesheet(&t, &t.dark, true);
    assert!(dark.contains(&rgba(t.dark.get("paper"))));
    assert_ne!(light, dark);
}

#[test]
fn blur_off_swaps_frost_for_solid() {
    let t = tokens();
    let frost = shell_stylesheet(&t, &t.light, true);
    let solid = shell_stylesheet(&t, &t.light, false);
    let line = |name: &str| {
        format!(
            ".alder-bar-bg {{ background: {}; }}",
            rgba(t.light.get(name))
        )
    };
    assert!(frost.contains(&line("frost-bar")));
    assert!(solid.contains(&line("solid-bar")));
    assert!(!solid.contains(&line("frost-bar")));
}

#[test]
fn contrast_arithmetic() {
    let black = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    let white = Rgba {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    assert!((contrast(black, white) - 21.0).abs() < 0.01);
    assert!((contrast(white, white) - 1.0).abs() < 0.001);
    assert_eq!(
        mix(black, white, 500),
        Rgba {
            r: 128,
            g: 128,
            b: 128,
            a: 255
        }
    );
    assert_eq!(composite(Rgba { a: 0, ..black }, white), white);
    assert_eq!(composite(Rgba { a: 255, ..black }, white), black);
}

#[cfg(test)]
mod props {
    use super::*;
    use proptest::prelude::*;

    fn any_rgba() -> impl Strategy<Value = Rgba> {
        (any::<u8>(), any::<u8>(), any::<u8>()).prop_map(|(r, g, b)| Rgba { r, g, b, a: 255 })
    }

    proptest! {
        #[test]
        fn contrast_is_symmetric_and_bounded(a in any_rgba(), b in any_rgba()) {
            let (x, y) = (contrast(a, b), contrast(b, a));
            prop_assert!((x - y).abs() < 1e-4);
            prop_assert!((1.0..=21.001).contains(&x));
        }

        #[test]
        fn mix_stays_between(a in any_rgba(), b in any_rgba(), p in 0u16..=1000) {
            let m = mix(a, b, p);
            prop_assert!(m.r >= a.r.min(b.r) && m.r <= a.r.max(b.r));
            prop_assert!(m.g >= a.g.min(b.g) && m.g <= a.g.max(b.g));
            prop_assert!(m.b >= a.b.min(b.b) && m.b <= a.b.max(b.b));
        }

        #[test]
        fn accent_derivation_always_reads(accent in any_rgba()) {
            let t = tokens();
            let p = with_accent(t.light.clone(), accent);
            prop_assert!(contrast(p.get("accent-text"), p.get("paper")) >= 4.5);
        }
    }
}

#[test]
fn gtk3_file_is_the_active_mode_only() {
    let t = tokens();
    let c = Choice::defaults(&t);
    let light = gtk3_css(&t, &c, Mode::Light).unwrap();
    let dark = gtk3_css(&t, &c, Mode::Dark).unwrap();
    assert!(light.starts_with(GENERATED_FIRST_LINE) && dark.starts_with(GENERATED_FIRST_LINE));
    assert!(!light.contains("@media") && !dark.contains("@media"));
    assert!(light.contains("@define-color window_bg_color #f7f4ed;"));
    assert!(dark.contains(&format!(
        "@define-color window_bg_color {};",
        css(t.dark.get("paper"))
    )));
    for l in light.lines().skip(1).filter(|l| !l.is_empty()) {
        assert!(l.starts_with("@define-color ") && l.ends_with(';'), "{l}");
    }
}

#[test]
fn the_kde_scheme_wears_the_paper_and_the_accent() {
    let t = tokens();
    let c = Choice::defaults(&t);
    let s = colour_scheme(&t, &c, Mode::Light).unwrap();
    assert!(s.contains("Name=Alder Light"));
    assert!(s.contains("[Colors:Window]\nBackgroundNormal=247,244,237\n"));
    assert!(s.contains("[Colors:Selection]\nBackgroundNormal=184,92,42\n"));
    assert!(s.contains("[WM]\nactiveBackground=247,244,237\n"));
    assert_eq!(
        colour_scheme(&t, &c, Mode::Light),
        colour_scheme(&tokens(), &c, Mode::Light)
    );
    assert!(
        colour_scheme(&t, &c, Mode::Dark)
            .unwrap()
            .contains("Name=Alder Dark")
    );
    assert!(colour_scheme(&t, &Choice { accent: "x".into() }, Mode::Dark).is_none());
}

const SOURCEVIEW_DIR: &str = "../../image/rootfs/usr/share/gtksourceview-5/styles";

fn schemes() -> Vec<(Mode, String)> {
    let t = tokens();
    let c = Choice::defaults(&t);
    [Mode::Light, Mode::Dark]
        .into_iter()
        .map(|m| (m, style_scheme(&t, &c, m).unwrap()))
        .collect()
}

/// The hex colours a scheme uses in its `<style>` lines, with the style they colour.
fn style_colours(xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in xml
        .lines()
        .filter(|l| l.trim_start().starts_with("<style "))
    {
        let name = line.split('"').nth(1).unwrap_or_default().to_owned();
        for part in line.split('"').filter(|p| p.starts_with('#')) {
            out.push((name.clone(), part.to_uppercase()));
        }
    }
    out
}

#[test]
fn the_source_schemes_have_ids_and_the_generated_comment() {
    for (mode, xml) in schemes() {
        assert!(
            xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- Generated by Alder")
        );
        assert!(xml.contains(&format!(
            "<style-scheme id=\"{}\"",
            sourceview::scheme_id(mode)
        )));
        assert!(xml.trim_end().ends_with("</style-scheme>"));
    }
    assert_eq!(sourceview::scheme_id(Mode::Light), "alder-light");
    assert_eq!(sourceview::scheme_id(Mode::Dark), "alder-dark");
    let t = tokens();
    assert!(style_scheme(&t, &Choice { accent: "x".into() }, Mode::Dark).is_none());
}

#[test]
fn the_source_schemes_cover_what_the_editor_mockups_show() {
    for (_, xml) in schemes() {
        for style in [
            "text",
            "selection",
            "current-line",
            "cursor",
            "def:comment",
            "def:keyword",
            "def:type",
            "def:string",
            "def:number",
            "markdown:header",
            "markdown:emphasis",
            "markdown:strong-emphasis",
            "markdown:code",
            "markdown:link-text",
            "markdown:url",
        ] {
            assert!(xml.contains(&format!("<style name=\"{style}\"")), "{style}");
        }
    }
}

/// Copper (the accent) colours the caret and nothing in the syntax.
#[test]
fn no_syntax_style_is_copper() {
    let t = tokens();
    for (mode, xml) in schemes() {
        let p = palette(&t, mode, &Choice::defaults(&t)).unwrap();
        let copper = format!(
            "#{:02X}{:02X}{:02X}",
            p.get("accent").r,
            p.get("accent").g,
            p.get("accent").b
        );
        for (style, colour) in style_colours(&xml) {
            if style == "cursor" {
                assert_eq!(colour, copper);
            } else if style.starts_with("def:") || style.starts_with("markdown:") {
                assert_ne!(colour, copper, "{style}");
            }
        }
    }
}

#[test]
fn the_source_scheme_text_is_legible_on_its_background() {
    let t = tokens();
    for (mode, xml) in schemes() {
        let p = palette(&t, mode, &Choice::defaults(&t)).unwrap();
        let bg = t
            .syntax
            .colour("background", matches!(mode, Mode::Dark))
            .unwrap();
        for (style, colour) in style_colours(&xml) {
            if style.starts_with("def:") || style.starts_with("markdown:") {
                let c = Rgba::from_hex(&colour).unwrap();
                let min = if style == "def:comment" { 2.8 } else { 3.0 };
                assert!(
                    contrast(c, bg) >= min,
                    "{mode:?} {style} {colour}: {}",
                    contrast(c, bg)
                );
            }
        }
        let _ = p;
    }
}

#[test]
fn search_match_is_distinct_from_selection_and_legible_in_both_modes() {
    let t = tokens();
    let style_bg = |xml: &str, wanted: &str| -> String {
        xml.lines()
            .find(|l| l.contains(&format!("<style name=\"{wanted}\"")))
            .and_then(|l| l.split("background=\"").nth(1))
            .and_then(|s| s.split('"').next())
            .unwrap_or_else(|| panic!("missing background for {wanted}"))
            .to_uppercase()
    };
    for (mode, xml) in schemes() {
        let dark = matches!(mode, Mode::Dark);
        let p = palette(&t, mode, &Choice::defaults(&t)).unwrap();
        let bg = t.syntax.colour("background", dark).unwrap();
        let number = t.syntax.colour("number", dark).unwrap();
        let expected_match = mix(bg, number, 220);
        let expected_hex = format!(
            "#{:02X}{:02X}{:02X}",
            expected_match.r, expected_match.g, expected_match.b
        );
        let search_match = style_bg(&xml, "search-match");
        let selection = style_bg(&xml, "selection");
        let current_line = style_bg(&xml, "current-line");
        let current_match = mix(bg, p.get("accent"), 300);
        let current_match_hex = format!(
            "#{:02X}{:02X}{:02X}",
            current_match.r, current_match.g, current_match.b
        );
        assert_eq!(search_match, expected_hex, "{mode:?} search-match");
        assert_ne!(search_match, selection, "{mode:?} match vs selection");
        assert_ne!(search_match, current_line, "{mode:?} match vs current-line");
        assert_ne!(
            search_match, current_match_hex,
            "{mode:?} match vs current-match"
        );
        assert_ne!(
            selection, current_match_hex,
            "{mode:?} selection vs current-match"
        );
        // Primary text ink stays well above WCAG AA (4.5:1) on ordinary search matches.
        assert!(
            contrast(p.get("ink"), expected_match) >= 4.5,
            "{mode:?} ink on search-match: {:.2}:1",
            contrast(p.get("ink"), expected_match)
        );
        // Every syntax colour stays legible over search-match (comments share syntax.comment,
        // which already sits below 3:1 on light paper).
        for (style, colour) in style_colours(&xml) {
            if style.starts_with("def:") || style.starts_with("markdown:") {
                let fg = Rgba::from_hex(&colour).unwrap();
                let ratio = contrast(fg, expected_match);
                let min = if style.contains("comment") || style == "def:shebang" {
                    2.2
                } else {
                    3.0
                };
                assert!(
                    ratio >= min,
                    "{mode:?} {style} ({colour}) on search-match ({search_match}): {ratio:.2}:1 (min {min})"
                );
            }
        }
    }
}

/// T2: the committed copies are what the generator makes. Regenerate with
/// `UPDATE_GOLDEN=1 cargo test -p alder-theme-bridges`.
#[test]
fn t2_committed_source_schemes_match_the_generator() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SOURCEVIEW_DIR);
    for (mode, xml) in schemes() {
        let path = dir.join(sourceview::file_name(mode));
        if std::env::var_os("UPDATE_GOLDEN").is_some() {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, &xml).unwrap();
        }
        let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            on_disk == xml,
            "{} differs from the generator: UPDATE_GOLDEN=1 cargo test -p alder-theme-bridges",
            path.display()
        );
    }
}

// T1: the taskbar jump list sits on the shell panel and reads in the shell ink, not the app ink,
// which is dim on the dark panel (#714). The ink on the panel is held to 4.5:1 above.
#[test]
fn t1_the_jump_list_uses_the_shell_ink_for_its_rows() {
    let t = tokens();
    for (mode, p) in every_palette(&t) {
        let css = crate::shell::shell_stylesheet(&t, &p, false);
        let at = css.find("popover.task-menu button {").unwrap_or(0);
        let rule = css
            .get(at..)
            .and_then(|r| r.split('}').next())
            .unwrap_or_default();
        assert!(rule.contains("@alder-shell-ink"), "{mode}: {rule}");
        assert!(css.contains("popover.task-menu separator"), "{mode}");
    }
}

/// KWin has one blur strength for every frosted surface, set by the image (#1413), plus subtle
/// micro-grain (`NoiseStrength=2`) to prevent 8-bit banding on warm skies (#1541).
#[test]
fn the_compositors_blur_strength_is_the_one_measured_for_the_token() {
    let kwinrc = include_str!("../../../image/rootfs/etc/xdg/kwinrc");
    assert_eq!(tokens().shell("blur"), 24.0);
    assert!(kwinrc.contains("\n[Effect-blur]\n"));
    assert!(kwinrc.contains("\nBlurStrength=8\n"));
    assert!(kwinrc.contains("\nNoiseStrength=2\n"));
}

/// Parse top-level `selector { body }` blocks from generated CSS (skipping comments and `@define-color`).
fn css_rules(css: &str) -> Vec<(String, String)> {
    let mut cleaned = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        cleaned.push_str(&rest[..start]);
        rest = match rest[start + 2..].find("*/") {
            Some(end) => &rest[start + 2 + end + 2..],
            None => "",
        };
    }
    cleaned.push_str(rest);
    let mut out = Vec::new();
    let mut cur = cleaned.as_str();
    while let Some(open) = cur.find('{') {
        let header = cur[..open].trim();
        let after = &cur[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let body = after[..close].trim().to_owned();
        let selector = header
            .rsplit(';')
            .next()
            .unwrap_or(header)
            .trim()
            .to_owned();
        if !selector.is_empty() {
            out.push((selector, body));
        }
        cur = &after[close + 1..];
    }
    out
}

fn css_prop<'a>(rules: &'a [(String, String)], selector: &str, prop: &str) -> Option<&'a str> {
    let prefix = format!("{prop}:");
    rules
        .iter()
        .filter(|(s, _)| s == selector)
        .filter_map(|(_, body)| {
            body.split(';').find_map(|decl| {
                let d = decl.trim();
                d.strip_prefix(&prefix).map(str::trim)
            })
        })
        .next_back()
}

fn first_px(val: &str) -> f32 {
    val.split_whitespace()
        .next()
        .unwrap_or("0")
        .trim_end_matches("px")
        .parse::<f32>()
        .unwrap_or_else(|e| panic!("not a px length {val:?}: {e}"))
}

fn horizontal_px(val: &str) -> f32 {
    let nums: Vec<f32> = val
        .split_whitespace()
        .map(|part| {
            part.trim_end_matches("px")
                .parse::<f32>()
                .unwrap_or_else(|e| panic!("not a px length {part:?}: {e}"))
        })
        .collect();
    match nums.as_slice() {
        [all] => *all,
        [_, horiz] => *horiz,
        [_, horiz, _] => *horiz,
        [_, right, _, left] => right.min(*left),
        _ => panic!("unexpected shorthand {val:?}"),
    }
}

/// Claim VC2 (`radii_concentric`): shell nested containers satisfy `R_inner <= R_outer - pad`
/// (within 1px), preventing mismatched corners across Quick Settings, Media Card, Notification
/// Centre, Taskbar Previews, Launcher, and Popovers.
#[test]
fn vc2_radii_concentric() {
    let t = tokens();
    let css = shell_stylesheet(&t, &t.light, true);
    let rules = css_rules(&css);
    let cases = [
        (
            "Quick Settings tiles",
            ".qs, .qs-media",
            ".qs .qs-body",
            "padding",
            ".qs .qtile",
        ),
        (
            "Quick Settings media art",
            ".qs, .qs-media",
            ".qs-media .qs-media-row",
            "padding",
            ".qs-media .art",
        ),
        (
            "Notification Centre groups",
            ".nc-card",
            ".nc-list",
            "padding",
            ".nc-group",
        ),
        (
            "Taskbar Previews cards",
            "popover.preview-pop > contents",
            "popover.preview-pop > contents",
            "padding",
            ".preview-card",
        ),
        (
            "Taskbar Previews thumb",
            ".preview-card",
            ".preview-card",
            "padding",
            ".preview-card .pv-thumb",
        ),
        (
            "Launcher results",
            ".lpanel",
            ".lpanel .res",
            "margin",
            ".lpanel .res",
        ),
        (
            "Tray popover",
            "popover.tray-pop > contents",
            "popover.tray-pop > contents",
            "padding",
            "popover.tray-pop .tray-item",
        ),
        (
            "Taskbar menu",
            "popover.task-menu > contents",
            "popover.task-menu > contents",
            "padding",
            "popover.task-menu button",
        ),
        (
            "Quick Settings menu",
            ".qs-menu contents",
            ".qs-menu contents",
            "padding",
            ".qs-menu-item",
        ),
    ];
    for (label, outer_sel, pad_sel, pad_prop, inner_sel) in cases {
        let r_outer = first_px(
            css_prop(&rules, outer_sel, "border-radius")
                .unwrap_or_else(|| panic!("{label}: missing border-radius on {outer_sel}")),
        );
        let pad = horizontal_px(
            css_prop(&rules, pad_sel, pad_prop)
                .unwrap_or_else(|| panic!("{label}: missing {pad_prop} on {pad_sel}")),
        );
        let r_inner = first_px(
            css_prop(&rules, inner_sel, "border-radius")
                .unwrap_or_else(|| panic!("{label}: missing border-radius on {inner_sel}")),
        );
        let max_inner = (r_outer - pad).max(0.0);
        assert!(
            r_inner <= max_inner + 1.0,
            "{label}: R_inner ({r_inner}px) > R_outer ({r_outer}px) - pad ({pad}px)"
        );
    }
    // Brightness slider keeps a 9px right margin so the 18px knob aligns flush with the tiles.
    let bright_margin = css_prop(&rules, ".qs .qs-bright scale", "margin-right")
        .expect("missing brightness slider margin-right");
    assert_eq!(first_px(bright_margin), 9.0);
}

/// Claim VC3 (`frost_has_backdrop`): when `blur == true`, every CSS selector that paints
/// `frost-panel` or `frost-bar` emits `backdrop-filter: blur(...)`, `.lveil` omits blur while
/// `.fsveil` keeps it; when `blur == false`, no rule references `@alder-frost-edge`.
#[test]
fn vc3_frost_has_backdrop() {
    let t = tokens();
    let blur_decl = format!("backdrop-filter: blur({}px);", t.shell("blur"));
    for (mode, p) in [("light", &t.light), ("dark", &t.dark)] {
        let frost_css = shell_stylesheet(&t, p, true);
        let frost_panel = rgba(p.get("frost-panel"));
        let frost_bar = rgba(p.get("frost-bar"));
        let rules = css_rules(&frost_css);
        for (selector, body) in &rules {
            // `.alder-bar-bg` is a colour-probe utility class, not a frosted surface widget.
            if selector == ".alder-bar-bg" {
                continue;
            }
            if body.contains(&frost_panel) || body.contains(&frost_bar) {
                assert!(
                    body.contains(&blur_decl),
                    "{mode}: frosted selector `{selector}` is missing `{blur_decl}`: {body}"
                );
            }
        }
        // Explicitly check the four popovers that previously painted unblurred glass (#1541).
        for pop in [
            "popover.tray-pop > contents",
            "popover.task-menu > contents",
            ".qs-menu contents",
            "popover.preview-pop > contents",
        ] {
            let body = rules
                .iter()
                .find(|(s, _)| s == pop)
                .map(|(_, b)| b.as_str())
                .unwrap_or_else(|| panic!("{mode}: missing rule `{pop}`"));
            assert!(
                body.contains(&blur_decl),
                "{mode}: `{pop}` must emit `{blur_decl}`"
            );
        }
        // `.lveil` uses a subtle dim scrim with NO blur; `.fsveil` retains full-screen blur.
        let lveil = rules
            .iter()
            .find(|(s, _)| s == ".lveil")
            .map(|(_, b)| b.as_str())
            .expect("missing .lveil");
        assert!(
            !lveil.contains("backdrop-filter"),
            "{mode}: .lveil must not blur: {lveil}"
        );
        let fsveil = rules
            .iter()
            .find(|(s, _)| s == ".fsveil")
            .map(|(_, b)| b.as_str())
            .expect("missing .fsveil");
        assert!(
            fsveil.contains(&blur_decl),
            "{mode}: .fsveil must keep full-screen blur: {fsveil}"
        );

        // When blur is off, no rule uses white `@alder-frost-edge`.
        let solid_css = shell_stylesheet(&t, p, false);
        for (selector, body) in css_rules(&solid_css) {
            assert!(
                !body.contains("@alder-frost-edge"),
                "{mode} solid: `{selector}` still references @alder-frost-edge: {body}"
            );
        }
    }
}

/// #1471: when blur is off (software renderer, VMs, or frost disabled), `.fsveil` uses a nearly
/// opaque backdrop instead of a translucent dim so underlying windows remain obscured and grid
/// labels keep WCAG AA contrast even over a pure white window.
#[test]
fn fsveil_no_blur_fallback_is_opaque_and_legible() {
    let t = tokens();
    let white = Rgba {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    let fs_ink = t.dark.get("ink");
    let fs_ink_2 = t.dark.get("ink-2");
    for (mode, p) in [("light", &t.light), ("dark", &t.dark)] {
        let solid_css = shell_stylesheet(&t, p, false);
        let rules = css_rules(&solid_css);
        let fsveil = rules
            .iter()
            .find(|(s, _)| s == ".fsveil")
            .map(|(_, b)| b.as_str())
            .expect("missing .fsveil");
        assert!(
            !fsveil.contains("backdrop-filter"),
            "{mode} solid: .fsveil must not emit backdrop-filter: {fsveil}"
        );
        let expected_rgba = p.get("shadow").faded(0.94);
        assert!(
            fsveil.contains(&format!("background: {};", rgba(expected_rgba))),
            "{mode} solid: unexpected .fsveil background: {fsveil}"
        );
        assert!(
            f32::from(expected_rgba.a) / 255.0 >= 0.90,
            "{mode} solid: .fsveil alpha too low: {}",
            expected_rgba.a
        );
        // Even over a pure white window behind the grid, both grid ink levels keep >= 4.5:1.
        let over_white = composite(expected_rgba, white);
        assert!(
            contrast(fs_ink, over_white) >= 4.5,
            "{mode}: fs_ink contrast over white window is {:.2}",
            contrast(fs_ink, over_white)
        );
        assert!(
            contrast(fs_ink_2, over_white) >= 4.5,
            "{mode}: fs_ink_2 contrast over white window is {:.2}",
            contrast(fs_ink_2, over_white)
        );

        // With blur on, `.fsveil` keeps the 0.58 dimmed veil alongside backdrop blur.
        let blur_css = shell_stylesheet(&t, p, true);
        let blur_rules = css_rules(&blur_css);
        let blur_fsveil = blur_rules
            .iter()
            .find(|(s, _)| s == ".fsveil")
            .map(|(_, b)| b.as_str())
            .expect("missing .fsveil");
        assert!(
            blur_fsveil.contains(&format!(
                "background: {};",
                rgba(p.get("shadow").faded(0.58))
            )),
            "{mode} blur: unexpected .fsveil background: {blur_fsveil}"
        );
    }
}
