//! The style cards' pictures: the wallpaper, one window and the taskbar, drawn from the tokens'
//! own palettes so that the Dark card is `color.dark` whatever the app is painted in. The shapes
//! are the art in `assets/preview.svg`; every colour is filled in here.

use alder_settings_model::{Preview, WallpaperPreview};
use alder_tokens::{Palette, Rgba, Tokens};
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;
use libadwaita::gtk::{gdk, gdk_pixbuf, gio, glib};

const WINDOW: &str = include_str!("../assets/preview.svg");
const DAWN: &str = include_str!("../../../../design/assets/wallpapers/fen-dawn.svg");
const DUSK: &str = include_str!("../../../../design/assets/wallpapers/fen-dusk.svg");
const NIGHT: &str = include_str!("../../../../design/assets/wallpapers/fen-night.svg");
/// Rendered at twice the drawn size, for sharp edges on a scaled output.
const SCALE: i32 = 2;
/// Maximum file size read for a user's own wallpaper thumbnail.
const MAX_PICTURE_BYTES: u64 = 64 * 1024 * 1024;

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

/// Thumbnail dimensions for the Wallpaper chooser (`13w`, `13x`), derived from spacing tokens.
pub fn wallpaper_height(tokens: &Tokens) -> i32 {
    tokens.space("8").map_or(96, |v| (v * 3.0).round() as i32)
}

fn wallpaper_width(tokens: &Tokens) -> i32 {
    tokens.space("10").map_or(160, |v| (v * 4.0).round() as i32)
}

fn sized_wall(wallpaper: &str, width: i32, height: i32) -> String {
    wallpaper.replacen(
        r#"width="3840" height="2400""#,
        &format!(r#"width="{width}" height="{height}""#),
        1,
    )
}

fn wallpaper_svg(preview: WallpaperPreview, width: i32, height: i32) -> String {
    let body = match preview {
        WallpaperPreview::Dawn => sized_wall(DAWN, width, height),
        WallpaperPreview::Dusk => sized_wall(DUSK, width, height),
        WallpaperPreview::Night => sized_wall(NIGHT, width, height),
        WallpaperPreview::Split => {
            let dawn = sized_wall(DAWN, width, height);
            let dusk = sized_wall(DUSK, width, height);
            let top = width.saturating_mul(56) / 100;
            let bottom = width.saturating_mul(44) / 100;
            format!(
                r#"{dawn}<clipPath id="wp-split"><polygon points="{top},0 {width},0 {width},{height} {bottom},{height}"/></clipPath><g clip-path="url(#wp-split)">{dusk}</g>"#
            )
        }
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">{body}</svg>"#
    )
}

/// Fallback vector scene for a picture path that cannot be read from disk (such as a fixture),
/// painted purely from design tokens.
fn own_fallback_svg(tokens: &Tokens, dark: bool) -> String {
    let palette = if dark { &tokens.dark } else { &tokens.light };
    let sky = hex(palette.get("info-soft"));
    let sun = hex(palette.get("warn"));
    let sea_back = hex(palette.get("brand-2"));
    let sea_front = hex(palette.get("info"));
    let sail = hex(palette.get("knob"));
    let jib = hex(palette.get("danger"));
    let hull = hex(palette.get("ink-2"));
    format!(
        r#"<svg viewBox="0 0 160 100" xmlns="http://www.w3.org/2000/svg"><rect width="160" height="100" fill="{sky}"/><circle cx="122" cy="26" r="11" fill="{sun}"/><path d="M0 62 Q40 50 80 61 T160 58 V100 H0Z" fill="{sea_back}"/><path d="M0 78 Q45 70 90 79 T160 76 V100 H0Z" fill="{sea_front}"/><path d="M58 64 L58 30 L82 64Z" fill="{sail}"/><path d="M55 64 L55 38 L40 64Z" fill="{jib}"/><path d="M36 66 H86 L78 73 H45Z" fill="{hull}"/></svg>"#
    )
}

fn load_picture_texture(path: &str, width: i32, height: i32) -> Option<gdk::Texture> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_PICTURE_BYTES {
        return None;
    }
    let pixbuf = gdk_pixbuf::Pixbuf::from_file_at_scale(
        path,
        width.saturating_mul(SCALE),
        height.saturating_mul(SCALE),
        true,
    )
    .inspect_err(|error| tracing::debug!(%error, path, "cannot load wallpaper thumbnail"))
    .ok()?;
    Some(gdk::Texture::for_pixbuf(&pixbuf))
}

fn framed_wallpaper(height: i32, paintable: Option<&gdk::Texture>) -> gtk::Widget {
    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::Cover);
    picture.set_size_request(-1, height);
    picture.set_hexpand(true);
    picture.set_can_shrink(true);
    picture.add_css_class("wp-preview");
    picture.set_overflow(gtk::Overflow::Hidden);
    if let Some(paintable) = paintable {
        picture.set_paintable(Some(paintable));
    }
    picture.upcast()
}

/// A Fen thumbnail for the Wallpaper chooser (`13w`, `13x`).
pub fn wallpaper(tokens: &Tokens, preview: WallpaperPreview) -> gtk::Widget {
    let (width, height) = (wallpaper_width(tokens), wallpaper_height(tokens));
    let tex = texture(&wallpaper_svg(preview, width, height), width, height)
        .inspect_err(|error| tracing::warn!(%error, "cannot draw a wallpaper preview"))
        .ok();
    framed_wallpaper(height, tex.as_ref())
}

/// A user's own picture thumbnail for the Wallpaper chooser (`13x`), falling back to a token-drawn
/// placeholder if the path is not readable on disk.
pub fn own_wallpaper(tokens: &Tokens, path: &str, dark: bool) -> gtk::Widget {
    let (width, height) = (wallpaper_width(tokens), wallpaper_height(tokens));
    let tex = load_picture_texture(path, width, height).or_else(|| {
        texture(&own_fallback_svg(tokens, dark), width, height)
            .inspect_err(|error| tracing::warn!(%error, "cannot draw fallback wallpaper preview"))
            .ok()
    });
    framed_wallpaper(height, tex.as_ref())
}
