//! Presentation shared by the shell's processes: the stylesheet, generated from
//! `design/tokens.json` at build time of the tokens crate, and layer-shell set-up.
//!
//! No decisions live here. A colour, a radius, a size or a font in the stylesheet is a token; none
//! is written by hand (AGENTS.md: never hard-code a value that a token holds).

use alder_tokens::{Palette, Rgba, Tokens};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

mod css;
pub mod frost;

/// How the shell is coloured. Dark is one switch; the palette is `color.dark.default` until the
/// appearance service (M1) lets the user choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Light,
    Dark,
}

/// `rgba(r, g, b, a)` for GTK's CSS, from a token colour.
pub fn rgba(c: Rgba) -> String {
    format!(
        "rgba({}, {}, {}, {:.3})",
        c.r,
        c.g,
        c.b,
        f32::from(c.a) / 255.0
    )
}

/// The whole shell stylesheet for one colour scheme. Blur on: panels and the bar are the frosted
/// tokens (`frost-*`), drawn over whatever the compositor blurs behind them. Blur off: the opaque
/// `solid-*` tokens. See [`frost`].
pub fn stylesheet(tokens: &Tokens, scheme: Scheme, blur: bool) -> String {
    let palette: &Palette = match scheme {
        Scheme::Light => &tokens.light,
        Scheme::Dark => &tokens.dark,
    };
    css::build(tokens, palette, blur)
}

/// Load the stylesheet for the default display. Returns false when there is no display or the
/// tokens do not parse (the surface then runs unstyled, which is visible, not silent).
pub fn install_stylesheet(blur: bool) -> bool {
    let Ok(tokens) = Tokens::load() else {
        eprintln!("alder-ui: the embedded tokens do not parse");
        return false;
    };
    let Some(display) = gtk::gdk::Display::default() else {
        eprintln!("alder-ui: no display");
        return false;
    };
    // The shell's icons come from the Alder theme: Adwaita's symbolic set first, then whatever
    // the apps ship (see image/rootfs/usr/share/icons/Alder). The user's KDE icon theme (Breeze
    // has no Bluetooth or Wi-Fi-off glyphs) must not decide what the shell looks like.
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_icon_theme_name(Some("Alder"));
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&stylesheet(&tokens, Scheme::Light, blur));
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    true
}

/// A layer-shell surface: namespace, layer, anchors, and no keyboard (the bar, the toasts and the
/// wallpaper ask for none; KWin would give focus to a surface that did).
pub fn layer_surface(window: &gtk::Window, namespace: &str, layer: Layer, anchors: &[Edge]) {
    window.init_layer_shell();
    window.set_namespace(Some(namespace));
    window.set_layer(layer);
    window.set_keyboard_mode(KeyboardMode::None);
    for e in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(e, anchors.contains(&e));
    }
}

/// Whether the shell's panels are drawn frosted: wanted (on unless `ALDER_BLUR=0`; a switch in
/// Settings replaces this in M2) and possible (the compositor says it can blur, see [`frost`]).
/// Without either, panels use the opaque `solid-*` colours instead of translucent ones that would
/// show the windows behind them unblurred.
pub fn blur_enabled() -> bool {
    let wanted = std::env::var("ALDER_BLUR")
        .map(|v| v != "0")
        .unwrap_or(true);
    wanted && frost::supported()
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
