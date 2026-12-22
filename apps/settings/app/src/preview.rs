//! The style cards' pictures: the wallpaper, one window and the taskbar, drawn from the tokens'
//! own palettes so that the Dark card is `color.dark` whatever the app is painted in. The shapes
//! are the art in `assets/preview.svg`; every colour is filled in here.

use alder_settings_model::Preview;
use alder_tokens::{Palette, Rgba, Tokens};
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;
use libadwaita::gtk::{gdk, gdk_pixbuf, gio, glib};

const WINDOW: &str = include_str!("../assets/preview.svg");
const DAWN: &str = include_str!("../../../../design/assets/wallpapers/fen-dawn.svg");
const DUSK: &str = include_str!("../../../../design/assets/wallpapers/fen-dusk.svg");
/// Rendered at twice the drawn size, for sharp edges on a scaled output.
const SCALE: i32 = 2;

fn hex(c: Rgba) -> String {
    format!("#{:02X}{:02X}{:02X}{:02X}", c.r, c.g, c.b, c.a)
}

/// The desk in one palette, as SVG elements in a `width` by `height` box.
fn desk(palette: &Palette, accent: Rgba, wallpaper: &str, width: i32, height: i32) -> String {
    let wall = wallpaper.replacen(
        r#"width="3840" height="2400""#,
        &format!(r#"width="{width}" height="{height}""#),
        1,
    );
    let mut window = WINDOW.replace("@accent@", &hex(accent));
    for name in [
        "paper-side",
        "paper",
        "hairline",
        "solid-bar",
        "ink-3",
        "ink",
    ] {
        window = window.replace(&format!("@{name}@"), &hex(palette.get(name)));
    }
    format!("{wall}{window}")
}

fn svg(tokens: &Tokens, preview: Preview, accent: &str, width: i32, height: i32) -> String {
    let (light_accent, dark_accent) = tokens
        .accent(accent)
        .unwrap_or((tokens.light.get("accent"), tokens.dark.get("accent")));
    let light = desk(&tokens.light, light_accent, DAWN, width, height);
    let dark = desk(&tokens.dark, dark_accent, DUSK, width, height);
    let body = match preview {
        Preview::Light => light,
        Preview::Dark => dark,
        Preview::Split => {
            // The mockup's cut: from 56% along the top to 44% along the bottom.
            let top = width.saturating_mul(56) / 100;
            let bottom = width.saturating_mul(44) / 100;
            format!(
                r#"{light}<clipPath id="split"><polygon points="{top},0 {width},0 {width},{height} {bottom},{height}"/></clipPath><g clip-path="url(#split)">{dark}</g>"#
            )
        }
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">{body}</svg>"#
    )
}

fn texture(svg: &str, width: i32, height: i32) -> Result<gdk::Texture, glib::Error> {
    let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from(svg.as_bytes()));
    let pixels = gdk_pixbuf::Pixbuf::from_stream_at_scale(
        &stream,
        width.saturating_mul(SCALE),
        height.saturating_mul(SCALE),
        true,
        gio::Cancellable::NONE,
    )?;
    Ok(gdk::Texture::for_pixbuf(&pixels))
}

/// The picture of one style card. A picture that cannot be drawn is logged and left empty.
pub fn picture(tokens: &Tokens, preview: Preview, accent: &str) -> gtk::Widget {
    let size = |name| tokens.app(name).map_or(0, |v| v.round() as i32);
    let (width, height) = (
        size("settings-preview-width"),
        size("settings-preview-height"),
    );
    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::Cover);
    picture.set_size_request(width, height);
    picture.set_can_shrink(true);
    picture.add_css_class("preview");
    picture.set_overflow(gtk::Overflow::Hidden);
    match texture(&svg(tokens, preview, accent, width, height), width, height) {
        Ok(texture) => picture.set_paintable(Some(&texture)),
        Err(error) => tracing::warn!(%error, "cannot draw a style preview"),
    }
    picture.upcast()
}
