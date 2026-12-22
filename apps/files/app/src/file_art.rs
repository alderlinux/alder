//! Draws `alder_files_model::art`: a paper page with a tag in the grid, a tinted tile in lists.
use alder_files_model::art::{Tint, file_art};
use alder_ui::widgets;
use alder_view::IconName;
use libadwaita::{gtk, prelude::*};

/// Every tint with its CSS class and the token it is drawn in.
const TINTS: [(Tint, &str, &str); 9] = [
    (Tint::Copper, "files-tint-copper", "file-copper"),
    (Tint::Heather, "files-tint-heather", "file-heather"),
    (Tint::Fen, "files-tint-fen", "file-fen"),
    (Tint::Slate, "files-tint-slate", "file-slate"),
    (Tint::Grey, "files-tint-grey", "file-grey"),
    (Tint::Ok, "files-tint-ok", "ok"),
    (Tint::Warn, "files-tint-warn", "warn"),
    (Tint::Danger, "files-tint-danger", "danger"),
    (Tint::Info, "files-tint-info", "info"),
];

fn class(tint: Tint) -> &'static str {
    TINTS
        .iter()
        .find(|(t, ..)| *t == tint)
        .map_or("files-tint-grey", |(_, class, _)| class)
}

/// The colour rules for glyphs, list tiles and tags.
pub fn tint_css() -> String {
    TINTS
        .iter()
        .map(|(_, class, token)| {
            format!(
                "image.files-kind.{class} {{ color: @alder-{token}; }}\n\
                 image.files-entry-icon.{class} {{ background: alpha(@alder-{token}, 0.13); }}\n\
                 .files-grid .files-page .files-tag.{class} {{ background: @alder-{token}; }}\n"
            )
        })
        .collect()
}

// Sizes are the stylesheet's, so the pixel size the kit sets is cleared.
fn glyph(name: &'static str, tint: Tint) -> gtk::Image {
    // The names are constants of the generated set; a bad one would show as no glyph.
    let image = IconName::new(name)
        .map(|name| widgets::icon(&name))
        .unwrap_or_default();
    image.set_pixel_size(-1);
    image.add_css_class("files-kind");
    image.add_css_class(class(tint));
    image
}

/// The tile before a file's name in a list.
pub fn row(name: &str) -> gtk::Image {
    let art = file_art(name);
    let image = glyph(art.family.glyph(), art.tint);
    image.add_css_class("files-entry-icon");
    image.set_valign(gtk::Align::Center);
    image
}

/// The page that stands for a file in the grid, in a square of `size` beside the folders.
pub fn page(name: &str, size: i32) -> gtk::Widget {
    let art = file_art(name);
    let page = gtk::Overlay::new();
    page.add_css_class("files-page");
    page.set_halign(gtk::Align::Center);
    page.set_valign(gtk::Align::End);
    page.set_vexpand(true);
    let image = glyph(art.family.glyph(), art.tint);
    image.set_halign(gtk::Align::Center);
    image.set_valign(gtk::Align::Center);
    page.set_child(Some(&image));
    if let Some(tag) = art.tag {
        let label = gtk::Label::new(Some(tag));
        label.add_css_class("files-tag");
        label.add_css_class(class(art.tint));
        label.set_halign(gtk::Align::Start);
        label.set_valign(gtk::Align::End);
        page.add_overlay(&label);
    }
    let square = gtk::Box::new(gtk::Orientation::Vertical, 0);
    square.set_size_request(size, size);
    square.append(&page);
    square.upcast()
}
