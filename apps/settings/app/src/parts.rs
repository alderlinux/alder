//! The pieces the hardware pages build their rows from.

use alder_tokens::Tokens;
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;

use crate::pages::{icon, text};

/// A token of `app`, in whole pixels.
pub fn size(tokens: &Tokens, name: &str) -> i32 {
    tokens.app(name).map_or(0, |v| v.round() as i32)
}

pub fn space(tokens: &Tokens, step: &str) -> i32 {
    tokens.space(step).map_or(0, |v| v.round() as i32)
}

pub fn card() -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("list");
    card
}

pub fn row(tokens: &Tokens, class: Option<&str>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "3"));
    row.add_css_class("list-row");
    if let Some(class) = class {
        row.add_css_class(class);
    }
    row
}

/// A title over an optional line.
pub fn words(title: &str, detail: &str) -> gtk::Box {
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_valign(gtk::Align::Center);
    words.set_hexpand(true);
    words.append(&text(title, "row-title"));
    if !detail.is_empty() {
        let detail = text(detail, "hint");
        detail.set_wrap(true);
        words.append(&detail);
    }
    words
}

/// The square behind a row's glyph.
pub fn tile(tokens: &Tokens, glyph: &str, class: Option<&str>) -> gtk::CenterBox {
    let tile = gtk::CenterBox::new();
    tile.add_css_class("glyph");
    if let Some(class) = class {
        tile.add_css_class(class);
    }
    let side = size(tokens, "settings-glyph");
    tile.set_size_request(side, side);
    tile.set_valign(gtk::Align::Center);
    tile.set_center_widget(Some(&icon(glyph)));
    tile
}
