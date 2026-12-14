//! Groves' stylesheet: the kit's (`alder_ui`, which carries the palette, the monogram, chip,
//! status pill, empty state and toast) and, on top of it, the rules for what only Groves draws
//! (the sidebar, the card, the stats strip). Those are written here against the kit's named colours
//! and the tokens' radii and type sizes; none is a value of Groves' own.

use alder_tokens::Tokens;
use alder_ui::appearance;
use alder_ui::AppScheme;
use relm4::adw;
use relm4::gtk;

/// Install the kit's stylesheet and Groves' rules, and keep libadwaita's light or dark in step.
pub fn install() {
    let Ok(tokens) = Tokens::load() else {
        tracing::warn!("the embedded tokens do not parse");
        return;
    };
    let forced = crate::app::dev_var("GROVES_DARK").is_some();
    let scheme = if forced {
        AppScheme::Dark
    } else {
        AppScheme::System
    };
    alder_ui::install_app_stylesheet(scheme);
    if crate::app::fixture().is_some() {
        // A screenshot runs where the installed Alder icon theme is not: the kit's development copy
        // (which inherits Adwaita) stands in for it.
        alder_ui::widgets::register_dev_icons();
    }
    if let Some(display) = gtk::gdk::Display::default() {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&groves_rules(&tokens));
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
    // The palette is the kit's; libadwaita's own widgets follow the same switch.
    let manager = adw::StyleManager::default();
    let set = move |dark: bool| {
        manager.set_color_scheme(if dark {
            adw::ColorScheme::ForceDark
        } else {
            adw::ColorScheme::ForceLight
        });
    };
    if forced {
        set(true);
    } else {
        set(appearance::current().is_some_and(|a| a.dark()));
        appearance::watch(move |a| set(a.dark()));
    }
}

/// The rules only Groves needs.
fn groves_rules(t: &Tokens) -> String {
    let card = t.radius("card");
    let control = t.radius("control");
    let chip = t.radius("chip");
    let pill = t.radius("pill");
    let ty = |n: &str| t.type_size(n);
    let (caption, small, body, body_lg, title, heading, display) = (
        ty("caption"),
        ty("small"),
        ty("body"),
        ty("body-lg"),
        ty("title"),
        ty("heading"),
        ty("display"),
    );
    format!(
        r#"
/* the family is the kit's `.mono` */
.groves-mono {{ font-size: {small}px; }}

/* Sidebar */
.groves-sidebar {{ background: @sidebar_bg_color; border-right: 1px solid @sidebar_border_color; }}
.groves-sidebar-heading {{ font-size: {caption}px; font-weight: 700; letter-spacing: 0.06em; color: @alder-ink-3; margin: 14px 12px 4px 12px; }}
.groves-sidebar row {{ border-radius: {control}px; margin: 1px 8px; padding: 4px 6px; min-height: 36px; }}
.groves-sidebar row:selected {{ background: @alder-accent-soft; color: @alder-accent-text; }}
.groves-sidebar row:hover:not(:selected) {{ background: @alder-fill-1; }}
.groves-dot {{ min-width: 8px; min-height: 8px; border-radius: {pill}px; background: @alder-ink-3; opacity: 0.45; }}
.groves-dot.running {{ background: @alder-ok; opacity: 1; }}
.groves-dot.busy {{ background: @accent_bg_color; opacity: 1; }}
.groves-dot.attention {{ background: @alder-danger; opacity: 1; }}
.groves-dot.warn {{ background: @alder-warn; opacity: 1; }}

/* Card */
.groves-card {{ background: @card_bg_color; border-radius: {card}px; border: 1px solid @alder-hairline; padding: 16px; }}
.groves-card.focused, .groves-card:focus-within {{ border: 2px solid @accent_bg_color; padding: 15px; }}
.groves-card.dimmed {{ opacity: 0.55; }}

/* New grove: keep the radio's keyboard and checked state; draw the check at the end. */
.groves-distribution {{ background: @card_bg_color; border: 1px solid @alder-hairline; border-radius: {card}px; padding: 12px 9px; }}
.groves-distribution:hover {{ background: @alder-fill-1; }}
.groves-distribution:checked {{ border: 2px solid @accent_bg_color; padding: 11px 8px; }}
.groves-distribution:focus {{ box-shadow: 0 0 0 3px @alder-accent-soft; outline: 2px solid @accent_bg_color; outline-offset: 2px; }}
.groves-distribution > radio {{ -gtk-icon-size: 0px; -gtk-icon-source: none; min-height: 0; min-width: 0; margin: 0; padding: 0; border: none; opacity: 0; }}
.groves-distribution .alder-mono.lg {{ min-width: 34px; min-height: 34px; border-radius: {control}px; }}
.groves-distribution-title {{ font-weight: 600; font-size: {body}px; }}
.groves-tick {{ background: @accent_bg_color; color: @accent_fg_color; border-radius: {pill}px; opacity: 0; }}
.groves-distribution:checked .groves-tick {{ opacity: 1; }}

/* Header bar: soft rounded buttons, square window controls */
headerbar {{ box-shadow: none; }}
headerbar button:not(.suggested-action) {{ border-radius: {chip}px; background: @alder-fill-2; box-shadow: none; }}
headerbar windowcontrols button {{ border-radius: {chip}px; min-width: 30px; min-height: 30px; }}
headerbar windowcontrols.end {{ border-left: 1px solid @alder-hairline; padding-left: 6px; margin-left: 6px; }}
.groves-card-name {{ font-size: {title}px; font-weight: 600; }}
.groves-card-sub {{ color: @alder-ink-2; font-size: {body}px; }}

/* Stats strip */
.groves-stats {{ border: 1px solid @alder-hairline; border-radius: {control}px; background: @alder-fill-1; }}
.groves-stat {{ padding: 8px 14px; }}
.groves-stat-card .groves-stat {{ padding: 14px 16px; }}
.groves-stat-card {{ background: @card_bg_color; border-radius: {control}px; border: 1px solid @alder-hairline; }}
.groves-stat-sep {{ min-width: 1px; background: @alder-hairline; }}
.groves-stat-label {{ font-size: {caption}px; font-weight: 600; letter-spacing: 0.06em; color: @alder-ink-2; }}
.groves-stat-value {{ font-size: {body_lg}px; font-weight: 600; font-feature-settings: "tnum"; }}
.groves-stat-value.warn {{ color: @alder-warn-text; }}
.groves-stat-sub {{ font-size: {small}px; color: @alder-ink-2; }}

/* Detail view: sparklines and the disk bar draw in the text colour of their widget */
.groves-spark {{ color: @alder-ok; }}
.groves-link {{ color: @alder-accent-text; font-weight: 600; padding: 0; min-height: 0; min-width: 0; background: none; box-shadow: none; }}
.groves-history-dot {{ min-width: 9px; min-height: 9px; border-radius: {pill}px; border: 2px solid @alder-ink-3; }}
.groves-history-dot.latest {{ background: @alder-ok; border-color: @alder-ok; }}
.groves-history-row {{ padding: 6px 4px; }}

/* Block that replaces the stats strip (same height) */
.groves-block {{ border: 1px solid @alder-hairline; border-radius: {control}px; background: @alder-fill-1; padding: 10px 14px; }}
.groves-block.accent {{ background: @alder-accent-soft; }}
.groves-block.warn {{ background: @alder-warn-soft; }}
.groves-block.danger {{ background: @alder-danger-soft; }}
.groves-block-title {{ font-weight: 600; font-size: {body_lg}px; }}
.groves-block-detail {{ color: @alder-ink-2; font-size: {small}px; }}
.groves-block progressbar trough {{ min-height: 4px; }}
.groves-block progressbar progress {{ min-height: 4px; }}

/* Buttons on cards */
.groves-action {{ border-radius: {control}px; background: @alder-fill-2; padding: 6px 12px; min-height: 22px; font-weight: 500; box-shadow: none; }}
.groves-action:hover {{ background: @alder-fill-3; }}
.groves-action.suggested-action {{ background: @accent_bg_color; color: @accent_fg_color; }}
.groves-count {{ background: @alder-fill-3; border-radius: {pill}px; padding: 0 7px; font-size: {small}px; font-weight: 600; }}
.groves-card:focus-within .open-terminal {{ background: @accent_bg_color; color: @accent_fg_color; }}
.groves-card:focus-within .open-terminal:hover {{ background: @accent_bg_color; }}

/* Page chrome */
.groves-title {{ font-size: {heading}px; font-weight: 700; }}
.groves-footer {{ color: @alder-ink-2; font-size: {body}px; padding: 10px 20px; border-top: 1px solid @alder-hairline; }}
.groves-hero {{ font-size: {display}px; font-weight: 700; }}
.groves-muted {{ color: @alder-ink-2; }}
.groves-faint {{ color: @alder-ink-3; }}
.groves-kv-key {{ color: @alder-ink-3; font-size: {small}px; }}
.groves-option-card {{ background: @card_bg_color; border: 1px solid @alder-hairline; border-radius: {control}px; padding: 10px 12px; }}
.groves-option-card:checked, .groves-option-card.selected {{ border: 2px solid @accent_bg_color; padding: 9px 11px; }}
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_values_keep_tabular_figures() {
        let rules = groves_rules(&Tokens::load().unwrap());
        let value = rules
            .lines()
            .find(|line| line.starts_with(".groves-stat-value {"))
            .unwrap();
        assert!(value.contains(r#"font-feature-settings: "tnum";"#));
    }

    #[test]
    fn card_image_stat_headings_and_limits_use_the_second_ink() {
        let tokens = Tokens::load().expect("the tokens parse");
        let rules = groves_rules(&tokens);
        for selector in [".groves-card-sub", ".groves-stat-label", ".groves-stat-sub"] {
            let prefix = format!("{selector} {{");
            let rule = rules
                .lines()
                .find(|line| line.starts_with(&prefix))
                .unwrap();
            assert!(rule.contains("color: @alder-ink-2;"), "{rule}");
        }
        for (style, palette) in [("light", &tokens.light), ("dark", &tokens.dark)] {
            let appearance = appearance::Appearance {
                style: style.into(),
                accent: tokens.accent_names().1.into(),
            };
            let kit = alder_ui::app_stylesheet(&tokens, &appearance);
            let ink = alder_ui::rgba(palette.get("ink-2"));
            assert!(
                kit.contains(&format!("@define-color alder-ink-2 {ink};")),
                "{style}"
            );
        }
    }

    /// Every colour name the rules use is one the kit or libadwaita defines.
    #[test]
    fn the_rules_name_only_the_kits_colours() {
        let tokens = Tokens::load().expect("the tokens parse");
        let rules = groves_rules(&tokens);
        let kit = alder_ui::stylesheet(&tokens, alder_ui::Scheme::Light, false);
        for name in rules.split('@').skip(1) {
            let name: String = name
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if let Some(alder) = name.strip_prefix("alder-") {
                assert!(
                    kit.contains(&format!("@define-color alder-{alder} ")),
                    "{name}"
                );
            }
        }
        assert!(!rules.contains('#'), "a literal colour");
    }
}
