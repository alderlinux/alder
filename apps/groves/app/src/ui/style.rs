//! Groves' stylesheet: the kit's (`alder_ui`, which carries the palette, `.alder-card` +
//! `.dye-*`, `.alder-row.on` Strop selection rail, monogram, chip, status pill, segmented meter,
//! empty state and toast) and, on top of it, the rules for what only Groves draws (the sidebar
//! storage footer, the card's borderless hairline telemetry, the detail view and New grove sheet).
//! Every colour is an `@alder-*` or libadwaita named colour and every radius/size comes from
//! `Tokens::load()`.

use crate::ui::widgets::CARD_INSET;
use alder_tokens::Tokens;
use alder_ui::{AppScheme, appearance};
use libadwaita as adw;
use libadwaita::gtk;

/// Install Alder's stylesheet, dev icons, and Groves' rules, keeping libadwaita's light or dark
/// colour scheme in step with `scheme`.
pub fn install(scheme: AppScheme) {
    alder_ui::app::install(scheme);
    let Ok(tokens) = Tokens::load() else {
        tracing::warn!("the embedded tokens do not parse");
        return;
    };
    if let Some(display) = gtk::gdk::Display::default() {
        // Register the packaged artwork before constructing either Groves mark.
        gtk::IconTheme::for_display(&display)
            .add_search_path(concat!(env!("CARGO_MANIFEST_DIR"), "/../data/icons"));
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&groves_rules(&tokens));
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
        );
    }
    // Keep libadwaita's own widgets in sync with the chosen scheme.
    let manager = adw::StyleManager::default();
    let set = move |dark: bool| {
        manager.set_color_scheme(if dark {
            adw::ColorScheme::ForceDark
        } else {
            adw::ColorScheme::ForceLight
        });
    };
    match scheme {
        AppScheme::Dark => set(true),
        AppScheme::Light => set(false),
        AppScheme::System => {
            let dark = alder_ui::style::current(&tokens)
                .or_else(appearance::current)
                .is_some_and(|a| a.dark());
            set(dark);
            let set = std::rc::Rc::new(set);
            let again = std::rc::Rc::clone(&set);
            alder_ui::style::watch(move |a| set(a.dark()));
            appearance::watch(move |a| again(a.dark()));
        }
    }
}

/// Per-dye card focus and telemetry tint rules generated from the token palette.
fn dye_rules(t: &Tokens) -> String {
    let mut dyes: Vec<&str> = t.grove.names().collect();
    dyes.sort_unstable();
    let mut out = String::new();
    for name in dyes {
        // Preserve the 2px top grove-dye rule alongside the 3px Strop copper left selection rail.
        out.push_str(&format!(
            ".alder-card.dye-{name}.focused, \
             .groves-slot:focus .alder-card.dye-{name}, \
             .groves-slot:focus-within .alder-card.dye-{name} {{ \
             box-shadow: inset 0 2px 0 @alder-grove-{name}, \
             inset 3px 0 0 @alder-accent, \
             0 0 0 1px @alder-hairline-strong; }}\n\
             .groves-spark.groves-dye-{name} {{ color: @alder-grove-{name}; }}\n"
        ));
    }
    out
}

/// The rules only Groves needs.
fn groves_rules(t: &Tokens) -> String {
    let card = t.radius("card");
    let control = t.radius("control");
    let app = |name| t.app(name).unwrap_or_default();
    let mark = app("app-icon");
    let header = app("header-height");
    let tool = app("tool");
    let icon_sm = app("icon-sm");
    let wc = app("window-control");
    let wc_gap = app("window-control-gap");
    let pill = t.radius("pill");
    let ty = |n: &str| t.type_size(n);
    let display = ty("display");
    let (caption, small, body, body_lg, title, heading) = (
        ty("caption"),
        ty("small"),
        ty("body"),
        ty("body-lg"),
        ty("title"),
        ty("heading"),
    );
    let dyes = dye_rules(t);
    format!(
        r#"
/* the family is the kit's `.mono` */
.groves-mono {{ font-size: {small}px; }}

/* Sidebar: deep charcoal @alder-paper-side with kit button.alder-row.on Strop rail */
.groves-sidebar {{ background: @alder-paper-side; border-right: 1px solid @alder-hairline; }}
.groves-sidebar headerbar.groves-header {{ background: transparent; border-bottom: none; }}
.groves-sidebar .alder-side {{ background: transparent; border-right: none; min-width: 0; }}
.groves-mark {{ -gtk-icon-size: {mark}px; }}
.groves-start {{ font-size: {caption}px; font-weight: 620; letter-spacing: 0.04em; color: @alder-ink-2; }}
.groves-caption {{ font-size: {small}px; }}
.groves-storage {{ padding: 12px 14px 12px; border-top: 1px solid @alder-hairline; }}
.groves-storage-title {{ font-size: {small}px; font-weight: 580; color: @alder-ink-2; }}
.groves-storage-total {{ font-size: {small}px; font-weight: 560; font-feature-settings: "tnum"; color: @alder-ink; }}
.groves-storage-legend {{ font-size: {caption}px; font-feature-settings: "tnum"; color: @alder-ink-3; }}

/* Card: .alder-card + .dye-<grove> 2px top rule + .focused 3px Strop copper left rail */
.groves-grid {{ padding: 0 28px; }}
.groves-narrow .groves-grid {{ padding: 0 12px; }}
.groves-narrow .groves-stats .groves-stat {{ padding: 0 4px 0 8px; }}
.groves-slot {{ padding: 0; border-radius: {card}px; }}
.groves-slot:focus, .groves-slot:focus-within {{ outline: none; }}
.groves-card {{ padding: {CARD_INSET}px 22px {CARD_INSET}px; }}
.groves-card.dimmed > * {{ opacity: 0.55; }}
.groves-card .alder-mono.lg {{ font-size: 20px; border-radius: {control}px; }}
.groves-sidebar .alder-mono, .groves-card .alder-mono, .groves-starter .alder-mono {{
  background-image: linear-gradient(alpha(currentColor, 0.12), transparent 45%, alpha(@alder-hairline, 0.9));
  box-shadow: inset 0 1px alpha(currentColor, 0.22), inset 0 0 0 1px @alder-hairline, 0 1px 2px @alder-hairline; }}
.groves-card .alder-tag {{ box-shadow: inset 0 0 0 1px @alder-hairline; }}
{dyes}
/* Single disciplined copper primary CTA on the focused card */
.alder-card.focused .open-terminal:not(:disabled),
.groves-slot:focus .open-terminal:not(:disabled),
.groves-slot:focus-within .open-terminal:not(:disabled) {{ background: @alder-accent; color: @alder-accent-ink; font-weight: 600; }}
button.alder-btn.groves-update-btn {{ background: @alder-warn-soft; color: @alder-warn-text; box-shadow: inset 0 0 0 1px alpha(@alder-warn, 0.28); font-feature-settings: "tnum"; }}
button.alder-btn.groves-update-btn:hover {{ background: alpha(@alder-warn, 0.22); }}

/* New grove */
.groves-new floating-sheet > dimming {{ background: @alder-scrim; }}
.groves-new floating-sheet > sheet {{ box-shadow: 0 0 0 1px @alder-hairline-strong, 0 4px 10px alpha(@alder-shadow, 0.1), 0 30px 80px -10px alpha(@alder-shadow, 0.4); }}
.groves-new headerbar {{ min-height: 0; margin: 0; }}
.groves-new headerbar > windowhandle > box {{ padding: 24px 28px 4px; }}
.groves-new headerbar windowcontrols.end {{ border: none; padding: 0; margin: 0; }}
.groves-new headerbar windowcontrols button {{ min-width: 24px; min-height: 24px; padding: 0; background: none; }}
.groves-new-title {{ font-size: {heading}px; font-weight: 640; letter-spacing: -0.02em; }}
.groves-new preferencesgroup > box > .header {{ min-height: 0; margin: 0 2px 5px; }}
.groves-new .heading {{ color: @alder-ink-2; font-size: {caption}px; font-weight: 620; letter-spacing: 0.06em; text-transform: uppercase; }}
.groves-new entry {{ min-height: 32px; padding: 0 10px; border-radius: {control}px; background: @card_bg_color; box-shadow: inset 0 0 0 1px @alder-hairline-strong; }}
.groves-new entry:focus-within {{ outline: 2px solid @accent_bg_color; outline-offset: 0; }}
.groves-new button.alder-btn.primary:not(:disabled) {{ box-shadow: inset 0 1px alpha(currentColor, 0.2), 0 2px 3px alpha(@alder-shadow, 0.14); }}
.groves-new button.alder-btn.primary:disabled {{ background: @alder-accent-soft; color: @alder-ink-2; opacity: 1; filter: none; }}
.groves-new .boxed-list {{ border-radius: {card}px; box-shadow: 0 0 0 1px @alder-hairline, 0 1px 2px @alder-hairline; }}
.groves-new row > box.header {{ margin: 0 14px; min-height: 51px; }}
.groves-new row.groves-default-tabs > box.header {{ min-height: 39px; }}
.groves-new row label.title {{ font-weight: 560; }}
.groves-name-hint, .groves-new row label.subtitle {{ font-size: calc(({small}px + {body}px) / 2); color: @alder-ink-2; opacity: 1; }}
.groves-new switch {{ padding: 2px; }}
.groves-new switch > slider {{ min-width: 17px; min-height: 18px; }}

/* Native grouped radios: a persistent check for selection, a separate keyboard halo. */
.groves-new checkbutton {{ border-spacing: 0; }}
.groves-new checkbutton > radio {{ -gtk-icon-size: 0px; -gtk-icon-source: none; min-height: 0; min-width: 0; margin: 0; padding: 0; border: none; opacity: 0; }}
.groves-distribution {{ background: @card_bg_color; box-shadow: 0 0 0 1px @alder-hairline, 0 1px 2px @alder-hairline; border-radius: {card}px; padding: 13px 9px; }}
.groves-distribution:hover {{ background: @alder-fill-1; }}
.groves-distribution:checked {{ box-shadow: 0 0 0 2px @accent_bg_color; }}
.groves-distribution:focus {{ outline: 3px solid alpha(@accent_bg_color, 0.3); outline-offset: 2px; }}
.groves-distribution .alder-mono.lg {{ min-width: 34px; min-height: 34px; border-radius: {control}px;
  background-image: linear-gradient(alpha(currentColor, 0.12), transparent 45%, alpha(@alder-shadow, 0.12));
  box-shadow: inset 0 1px alpha(currentColor, 0.28), inset 0 0 0 1px @alder-hairline, 0 1px 2px alpha(@alder-shadow, 0.15); }}
.groves-distribution-title {{ letter-spacing: -0.015em; font-weight: 600; font-size: {body}px; }}
.groves-distribution-caption {{ font-size: {small}px; color: @alder-ink-2; }}
.groves-tick {{ min-width: 16px; min-height: 16px; background: @accent_bg_color; color: @accent_fg_color; border-radius: {pill}px; opacity: 0; }}
.groves-new checkbutton:checked .groves-tick {{ opacity: 1; }}
.groves-other-image {{ padding: 2px; color: @alder-ink-2; font-weight: 540; }}
.groves-other-image:hover {{ background: @alder-fill-1; }}
.groves-other-image:checked {{ color: @alder-accent-text; background: @alder-accent-soft; }}

/* The main window's two native header bars, not the dialogs. */
headerbar.groves-header {{ min-height: {header}px; padding-top: 0; padding-bottom: 0; box-shadow: none; border-bottom: 1px solid @alder-hairline; }}
.groves-header windowcontrols button {{ min-width: {wc}px; min-height: {wc}px; padding: 0; border-radius: {pill}px; }}
.groves-header windowcontrols.end {{ border-left: 1px solid @alder-hairline; padding: 0 8px 0 12px; margin: 6px 0 6px 8px; }}
.groves-header windowcontrols button + button {{ margin-left: calc({wc_gap}px - 3px); }}
.groves-header button.alder-tool:checked {{ background: @alder-fill-2; color: @alder-ink; }}
.groves-header-sub {{ font-size: {small}px; color: @alder-ink-3; margin-left: 8px; font-feature-settings: "tnum"; }}
.groves-card-name {{ font-size: {title}px; font-weight: 640; letter-spacing: -0.012em; }}
.groves-card-sub {{ color: @alder-ink-2; font-size: {body}px; }}
.groves-card-sub.groves-mono {{ font-size: {small}px; }}

/* Borderless hairline-separated tabular telemetry (no nested dark-grey sub-box cage) */
.groves-stats {{ background: transparent; box-shadow: none; border-radius: 0; border-top: 1px solid @alder-hairline; border-bottom: 1px solid @alder-hairline; padding: 14px 0; }}
.groves-stats .groves-stat {{ padding: 0 10px 0 12px; }}
.groves-stats .groves-stat:first-child {{ padding-left: 0; }}
.groves-stats .groves-stat + .groves-stat {{ border-left: 1px solid @alder-hairline; }}
.groves-stats .groves-stat-label {{ font-size: 10px; font-weight: 640; }}
.groves-stats .groves-stat-sub {{ font-size: {caption}px; }}
.groves-stat-card .groves-stat {{ padding: 14px 16px; }}
.groves-stat-card {{ background: @card_bg_color; border-radius: {control}px; border: 1px solid @alder-hairline; }}
.groves-stat-label {{ font-size: {caption}px; font-weight: 600; letter-spacing: 0.06em; color: @alder-ink-2; }}
.groves-stat-value {{ font-size: {body_lg}px; font-weight: 600; font-feature-settings: "tnum"; }}
.groves-stat-value.ok {{ color: @alder-ok-text; }}
.groves-stat-value.warn {{ color: @alder-warn-text; }}
.groves-stat-value.muted {{ color: @alder-ink-3; }}
.groves-stat-sub {{ font-size: {small}px; color: @alder-ink-2; font-feature-settings: "tnum"; }}

/* Sparklines and inline bars draw in the foreground colour of their widget */
.groves-spark {{ color: @alder-ok; }}
.groves-link {{ color: @alder-accent-text; font-weight: 600; padding: 0; min-height: 0; min-width: 0; background: none; box-shadow: none; }}
.groves-history-dot {{ min-width: 9px; min-height: 9px; border-radius: {pill}px; border: 2px solid @alder-ink-3; }}
.groves-history-dot.latest {{ background: @alder-ok; border-color: @alder-ok; }}
.groves-history-row {{ padding: 6px 4px; }}

.groves-detail .alder-mono.xl {{ font-size: {display}px; border-radius: {card}px; }}
.groves-detail-name {{ font-size: calc({heading}px * 1.2); font-weight: 600; letter-spacing: -0.02em; }}
.groves-detail .groves-stat-card, .groves-detail list.boxed-list {{ border: none; border-radius: {card}px; box-shadow: 0 0 0 1px @alder-hairline; }}
.groves-detail .groves-stat-card {{ background: @card_bg_color; min-height: 68px; padding: 14px 16px; }}
.groves-detail .groves-stat-value {{ font-size: {heading}px; font-weight: 600; letter-spacing: -0.02em; }}
.groves-detail preferencesgroup > box > box.header {{ min-height: 19px; margin: 0 2px; }}
.groves-detail label.heading, .groves-detail .groves-stat-label {{ color: @alder-ink-2; font-size: {caption}px; font-weight: 620; letter-spacing: 0.04em; }}
.groves-detail row {{ padding: 0; }}
.groves-detail row > box.header {{ margin: 0 16px; min-height: 55px; border-spacing: 8px; }}
.groves-detail row label.title {{ font-weight: 560; }}
.groves-detail .groves-stat-sub, .groves-detail row label.subtitle {{ font-size: {small}px; color: @alder-ink-2; opacity: 1; }}
.groves-detail .groves-properties row > box.header {{ min-height: 50px; }}
.groves-detail .groves-history row > box.header {{ min-height: 36px; }}
.groves-detail .groves-properties label.title {{ font-weight: 400; }}
.groves-property {{ padding: 6px 16px; min-height: 37px; }}
.groves-detail .groves-add-export > box.header {{ min-height: 44px; }}
.groves-export-icon {{ min-width: 30px; min-height: 30px; border-radius: {control}px; color: @alder-ink-2; box-shadow: inset 0 0 0 1px @alder-hairline-strong; }}
.groves-detail .alder-key {{ min-width: 10px; }}
.groves-detail button.destructive-action {{ color: @alder-danger-text; }}

/* Block that replaces the stats strip (same height) */
.groves-block {{ border: 1px solid @alder-hairline; border-radius: {control}px; background: @alder-fill-1; padding: 8px 12px; }}
.groves-block.accent {{ background: @alder-accent-soft; }}
.groves-block.warn {{ background: @alder-warn-soft; }}
.groves-block.danger {{ background: @alder-danger-soft; }}
.groves-block-title {{ font-weight: 600; font-size: {body_lg}px; }}
.groves-block-detail {{ color: @alder-ink-2; font-size: {small}px; }}
.groves-block progressbar trough {{ min-height: 4px; }}
.groves-block progressbar progress {{ min-height: 4px; }}

/* Overflow button */
.groves-more > button {{ min-height: {tool}px; min-width: {tool}px; padding: 0; border-radius: {control}px; color: @alder-ink-2; }}
.groves-more > button:not(:hover):not(:checked) {{ background: transparent; box-shadow: none; }}

/* Page chrome */
.groves-title {{ font-size: {heading}px; font-weight: 640; letter-spacing: -0.018em; }}
.groves-header box:not(.groves-narrow) > .groves-title:first-child {{ margin-left: 16px; }}
.groves-back-arrow {{ min-width: {tool}px; }}
.groves-parent {{ margin-left: 14px; font-size: {body}px; font-weight: 500; }}
.groves-separator {{ -gtk-icon-size: {icon_sm}px; margin-right: 6px; color: @alder-ink-3; }}
.groves-current {{ font-size: {body}px; font-weight: 680; color: @alder-ink; }}
.groves-footer {{ color: @alder-ink-2; font-size: {small}px; padding: 0 24px 0 28px; min-height: 36px; border-top: 1px solid @alder-hairline; font-feature-settings: "tnum"; }}
.groves-hint-label {{ color: @alder-ink-3; font-size: {small}px; }}
.groves-muted {{ color: @alder-ink-2; }}
.groves-faint {{ color: @alder-ink-3; }}
.groves-kv-key {{ color: @alder-ink-3; font-size: {small}px; }}

/* First run */
.groves-hero-mark {{ -gtk-icon-shadow: 0 8px 16px alpha(@alder-hairline, 1.8); }}
.groves-hero {{ font-size: 34px; font-weight: 480; letter-spacing: -0.018em; margin-top: 22px; }}
.groves-intro {{ font-size: 14.5px; line-height: 1.35; color: @alder-ink-2; margin-top: 10px; }}
button.alder-btn.groves-create {{ min-height: 38px; padding: 0 18px; margin-top: 22px; box-shadow: 0 1px 2px @alder-hairline; }}
.groves-start {{ margin: 34px 0 12px; }}
button.groves-starter {{ background: @card_bg_color; box-shadow: 0 0 0 1px @alder-hairline; border-radius: {card}px; padding: 0 12px; font-weight: normal; }}
button.groves-starter:hover {{ background: @alder-fill-1; }}
.groves-starter .alder-mono.lg {{ min-width: 34px; min-height: 34px; border-radius: {control}px; }}
.groves-hint {{ color: @alder-ink-2; font-size: {small}px; }}
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_uses_strop_copper_rail_and_emphasises_only_an_enabled_primary() {
        let tokens = Tokens::load().unwrap();
        let rules = groves_rules(&tokens);
        assert!(rules.contains("inset 3px 0 0 @alder-accent"));
        assert!(!rules.contains("outline: 2px solid @alder-accent;"));
        assert!(rules.contains(".alder-card.focused .open-terminal:not(:disabled)"));
        for focus in [":focus", ":focus-within"] {
            let slot = format!(".groves-slot{focus}");
            assert!(rules.contains(&format!("{slot} .open-terminal:not(:disabled)")));
        }
    }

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
        for selector in [
            ".groves-card-sub",
            ".groves-stat-label",
            ".groves-stat-sub",
            ".groves-footer",
            ".groves-muted",
            ".groves-intro",
        ] {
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
