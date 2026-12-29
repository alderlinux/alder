//! Presentation shared by the shell's processes: the stylesheet, generated from
//! `design/tokens.json` at build time of the tokens crate, and layer-shell set-up.
//!
//! No decisions live here. A colour, a radius, a size or a font in the stylesheet is a token; none
//! is written by hand (AGENTS.md: never hard-code a value that a token holds).

use alder_theme_bridges::libadwaita::definitions_for;
use alder_theme_bridges::{Choice, Mode, palette, shell_stylesheet};
use alder_tokens::{Palette, Tokens};
use gtk4 as gtk;
#[cfg(feature = "shell")]
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

pub mod app;
pub mod appearance;
pub mod dialogs;
#[cfg(feature = "shell")]
pub mod drop_down;
#[cfg(feature = "shell")]
pub mod frost;
pub mod global_keys;
pub mod keys;
pub mod style;
pub mod tasks;
pub mod text;
pub mod widgets;

/// How the shell is coloured. Dark is one switch, and there is one dark theme: `color.dark`, warm charcoal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Light,
    Dark,
}

pub use alder_theme_bridges::rgba;

/// The whole shell stylesheet for one colour scheme. Blur on: panels and the bar are the frosted
/// tokens (`frost-*`), drawn over whatever the compositor blurs behind them. Blur off: the opaque
/// `solid-*` tokens. See `frost` (feature `shell`).
pub fn stylesheet(tokens: &Tokens, scheme: Scheme, blur: bool) -> String {
    let palette: &Palette = match scheme {
        Scheme::Light => &tokens.light,
        Scheme::Dark => &tokens.dark,
    };
    shell_stylesheet(tokens, palette, blur)
}

/// The stylesheet for what the user chose (see [`appearance`]); the tokens' defaults when the
/// choice names something the tokens do not define.
pub fn stylesheet_for(tokens: &Tokens, a: &appearance::Appearance, blur: bool) -> String {
    let mode = if a.dark() { Mode::Dark } else { Mode::Light };
    let choice = Choice {
        accent: a.accent.clone(),
    };
    match palette(tokens, mode, &choice) {
        Some(p) => shell_stylesheet(tokens, &p, blur),
        None => stylesheet(
            tokens,
            if a.dark() {
                Scheme::Dark
            } else {
                Scheme::Light
            },
            blur,
        ),
    }
}

/// Which scheme an app is painted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppScheme {
    /// Follow the system: the Settings portal's colour scheme and accent (see [`style`]), or the
    /// appearance service's when there is no portal, light when neither answers; repainted when
    /// either reports a change. What an app does unless it is told otherwise.
    System,
    /// Always light.
    Light,
    /// Always dark: warm charcoal, the one dark theme (there is no choice of palette).
    Dark,
}

/// An app's whole stylesheet for one appearance: libadwaita's named colours (the window and view
/// backgrounds, the header bar, the sidebar, accent and status colours, all from the palette) and
/// then the kit's own CSS ([`stylesheet_for`]). The light and the dark sheet select different
/// `paper` tokens, so the window background differs.
pub fn app_stylesheet(tokens: &Tokens, a: &appearance::Appearance) -> String {
    format!(
        "{}\n{}",
        app_colours(tokens, a),
        stylesheet_for(tokens, a, false)
    )
}

/// libadwaita's named colours for `a`: the first half of [`app_stylesheet`].
fn app_colours(tokens: &Tokens, a: &appearance::Appearance) -> String {
    let mode = if a.dark() { Mode::Dark } else { Mode::Light };
    let choice = Choice {
        accent: a.accent.clone(),
    };
    palette(tokens, mode, &choice)
        .map(|p| definitions_for(&p))
        .unwrap_or_default()
}

/// The one supported call for a GTK app to install Alder's styling on the default display:
///
/// ```ignore
/// gtk::init()?;
/// alder_ui::install_app_stylesheet(alder_ui::AppScheme::System);
/// ```
///
/// Call it once, after GTK is initialised and before the first window is shown. It paints the
/// ordinary libadwaita window background and the kit's widgets in light or in warm charcoal and
/// also tells GTK which of the two it is, so stock widgets match. `AppScheme::System` follows the
/// user's choice and repaints when it changes; `Light` and `Dark` are fixed (an app's `--scheme`
/// flag, a screenshot). Returns false when there is no display or the tokens do not parse.
/// Not for the shell's own surfaces: they call [`install_stylesheet`].
pub fn install_app_stylesheet(scheme: AppScheme) -> bool {
    let Ok(tokens) = Tokens::load() else {
        tracing::error!("the embedded tokens do not parse");
        return false;
    };
    let Some(display) = gtk::gdk::Display::default() else {
        tracing::error!("no display");
        return false;
    };
    let accent = Choice::defaults(&tokens).accent;
    let fixed = |style: &str| appearance::Appearance {
        style: style.into(),
        accent: accent.clone(),
    };
    let initial = match scheme {
        AppScheme::System => style::current(&tokens)
            .or_else(appearance::current)
            .unwrap_or_else(|| fixed("light")),
        AppScheme::Light => fixed("light"),
        AppScheme::Dark => fixed("dark"),
    };
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_icon_theme_name(Some("Alder"));
        settings.set_gtk_application_prefer_dark_theme(initial.dark());
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&app_stylesheet(&tokens, &initial));
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    // The named colours again, above the user's `gtk.css`: that file is generated by Alder too, but
    // a running app never reads it again, so a new accent would lose to the one it started with.
    let colours = gtk::CssProvider::new();
    colours.load_from_string(&app_colours(&tokens, &initial));
    gtk::style_context_add_provider_for_display(
        &display,
        &colours,
        gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
    );
    if scheme == AppScheme::System {
        let repaint = move |a: appearance::Appearance| {
            if let Some(settings) = gtk::Settings::default() {
                settings.set_gtk_application_prefer_dark_theme(a.dark());
            }
            provider.load_from_string(&app_stylesheet(&tokens, &a));
            colours.load_from_string(&app_colours(&tokens, &a));
        };
        let repaint = std::rc::Rc::new(repaint);
        let again = std::rc::Rc::clone(&repaint);
        style::watch(move |a| repaint(a));
        appearance::watch(move |a| again(a));
    }
    true
}

/// Load the stylesheet for the default display, in the user's style and accent, and repaint when
/// the appearance service says either changed. Returns false when there is no display or the
/// tokens do not parse (the surface then runs unstyled, which is visible, not silent).
pub fn install_stylesheet(blur: bool) -> bool {
    let Ok(tokens) = Tokens::load() else {
        tracing::error!("the embedded tokens do not parse");
        return false;
    };
    let Some(display) = gtk::gdk::Display::default() else {
        tracing::error!("no display");
        return false;
    };
    // The shell's icons come from the Alder theme: Adwaita's symbolic set first, then whatever
    // the apps ship (see image/rootfs/usr/share/icons/Alder). The user's KDE icon theme (Breeze
    // has no Bluetooth or Wi-Fi-off glyphs) must not decide what the shell looks like.
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_icon_theme_name(Some("Alder"));
    }
    let provider = gtk::CssProvider::new();
    let initial = appearance::current().unwrap_or(appearance::Appearance {
        style: "light".into(),
        accent: Choice::defaults(&tokens).accent,
    });
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    // What is painted: the service's choice and its `frost`. A surface the compositor cannot blur
    // is opaque whatever the file says.
    let now = std::rc::Rc::new(std::cell::RefCell::new((
        initial,
        appearance::frost().unwrap_or(true),
    )));
    let paint = {
        let now = std::rc::Rc::clone(&now);
        std::rc::Rc::new(move || {
            let (choice, frost) = &*now.borrow();
            provider.load_from_string(&stylesheet_for(&tokens, choice, blur && *frost));
        })
    };
    paint();
    {
        let (now, paint) = (std::rc::Rc::clone(&now), std::rc::Rc::clone(&paint));
        appearance::watch(move |choice| {
            now.borrow_mut().0 = choice;
            paint();
        });
    }
    appearance::watch_frost(move |on| {
        now.borrow_mut().1 = on;
        paint();
    });
    true
}

/// A layer-shell surface: namespace, layer, anchors, and no keyboard (the bar, the toasts and the
/// wallpaper ask for none; KWin would give focus to a surface that did).
#[cfg(feature = "shell")]
pub fn layer_surface(window: &gtk::Window, namespace: &str, layer: Layer, anchors: &[Edge]) {
    window.init_layer_shell();
    window.set_namespace(Some(namespace));
    window.set_layer(layer);
    window.set_keyboard_mode(KeyboardMode::None);
    for e in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(e, anchors.contains(&e));
    }
}

/// Whether the shell's panels may be drawn frosted: wanted (on unless `ALDER_BLUR=0`; the `frost`
/// switch of `appearance.toml` is followed by [`install_stylesheet`]) and possible (the compositor says it can blur, see `frost`).
/// Without either, panels use the opaque `solid-*` colours instead of translucent ones that would
/// show the windows behind them unblurred.
#[cfg(feature = "shell")]
pub fn blur_enabled() -> bool {
    let wanted = std::env::var("ALDER_BLUR")
        .map(|v| v != "0")
        .unwrap_or(true);
    wanted && frost::supported()
}

/// An `xdg-activation` token for an app the shell is about to start, so the compositor lets it
/// take focus. `None` when there is no display or the compositor gives none.
pub fn activation_token() -> Option<String> {
    use gtk::prelude::DisplayExt;
    let context = gtk::gdk::Display::default()?.app_launch_context();
    gtk::gio::prelude::AppLaunchContextExt::startup_notify_id(
        &context,
        None::<&gtk::gio::AppInfo>,
        &[],
    )
    .map(|id| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stylesheet_uses_tokens_and_no_stray_hex() {
        let t = Tokens::load().unwrap();
        let light = stylesheet(&t, Scheme::Light, true);
        assert!(light.contains(&rgba(t.light.get("accent"))));
        assert!(light.contains("Inter"));
        assert!(
            !light.contains('#'),
            "colours come out as rgba() from tokens, never hand-written hex"
        );
        let dark = stylesheet(&t, Scheme::Dark, true);
        assert!(dark.contains(&rgba(t.dark.get("paper"))));
        assert_ne!(light, dark);
    }

    #[test]
    fn light_and_dark_app_sheets_select_their_own_paper() {
        let t = Tokens::load().unwrap();
        let accent = Choice::defaults(&t).accent;
        let sheet = |style: &str| {
            app_stylesheet(
                &t,
                &appearance::Appearance {
                    style: style.into(),
                    accent: accent.clone(),
                },
            )
        };
        let (light, dark) = (sheet("light"), sheet("dark"));
        let define = |p: &Palette| {
            format!(
                "@define-color window_bg_color {};",
                alder_theme_bridges::css(p.get("paper"))
            )
        };
        assert!(light.contains(&define(&t.light)), "light window background");
        assert!(dark.contains(&define(&t.dark)), "dark window background");
        assert_ne!(t.light.get("paper"), t.dark.get("paper"));
        assert!(!light.contains(&define(&t.dark)));
        assert!(!dark.contains(&define(&t.light)));
    }

    #[test]
    fn blur_off_swaps_frost_for_solid() {
        let t = Tokens::load().unwrap();
        let frost = stylesheet(&t, Scheme::Light, true);
        let solid = stylesheet(&t, Scheme::Light, false);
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
}
