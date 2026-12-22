//! About (`13l`): the mark and the version, this computer, and the folder of settings files.

use std::rc::Rc;

use alder_settings_model::{About, Event};
use alder_tokens::Tokens;
use libadwaita::gtk::prelude::*;
use libadwaita::gtk::{gdk, gdk_pixbuf, gio, glib};
use libadwaita::{self as adw, gtk};

use crate::pages::{Send, focus_name, icon, name, text as label};

/// Alder's own tile.
const MARK: &str = include_str!("../../../../../design/assets/app-icons/store.svg");

fn mark(size: i32) -> gtk::Image {
    // An image, not a picture: it takes the size asked for, where a picture takes its pixels'.
    let image = gtk::Image::new();
    image.set_pixel_size(size);
    let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_static(MARK.as_bytes()));
    // Twice the drawn size, for sharp edges on a scaled output.
    let twice = size.saturating_mul(2);
    match gdk_pixbuf::Pixbuf::from_stream_at_scale(
        &stream,
        twice,
        twice,
        true,
        gio::Cancellable::NONE,
    ) {
        Ok(pixels) => image.set_paintable(Some(&gdk::Texture::for_pixbuf(&pixels))),
        Err(error) => tracing::warn!(%error, "cannot draw the mark"),
    }
    image
}

pub fn draw(page: &About, tokens: &Tokens, send: &Send) -> gtk::Widget {
    let size = |name| tokens.app(name).map_or(-1, |v| v.round() as i32);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.add_css_class("page");

    let head = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    head.add_css_class("about-head");
    head.append(&mark(size("settings-mark")));
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_valign(gtk::Align::Center);
    let title = label(page.title.as_str(), "about-title");
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    words.append(&title);
    if let Some(on) = &page.running_on {
        words.append(&label(on.as_str(), "value"));
    }
    head.append(&words);
    column.append(&head);

    if !page.facts.is_empty() {
        column.append(&heading("This computer"));
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("list");
        for fact in &page.facts {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            row.add_css_class("list-row");
            row.add_css_class("fact-row");
            let key = label(fact.title.as_str(), "value");
            key.set_size_request(size("settings-fact-width"), -1);
            row.append(&key);
            let value = label(fact.value.as_str(), "fact");
            value.set_selectable(true);
            value.set_focusable(false);
            row.append(&value);
            card.append(&row);
        }
        column.append(&card);
    }

    column.append(&heading("Settings files"));
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("list");
    let inside = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let tile = icon("folder");
    tile.add_css_class("about-tile");
    tile.set_valign(gtk::Align::Center);
    inside.append(&tile);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_hexpand(true);
    words.append(&label(page.folder.title.as_str(), "row-title"));
    let hint = label(page.folder.hint.as_str(), "hint");
    // The folder's path in the fixed-width face, as drawn.
    let path = "~/.config/alder";
    hint.set_markup(
        &glib::markup_escape_text(page.folder.hint.as_str())
            .replace(path, &format!("<tt>{path}</tt>")),
    );
    hint.set_wrap(true);
    words.append(&hint);
    inside.append(&words);
    let out = icon("external-link");
    out.add_css_class("about-out");
    inside.append(&out);
    let row = gtk::Button::new();
    row.add_css_class("list-row");
    row.add_css_class("single");
    row.set_child(Some(&inside));
    row.set_widget_name(&focus_name("folder"));
    name(&row, &page.folder.label);
    let asked = Rc::clone(send);
    row.connect_clicked(move |_| asked(Event::OpenSettingsFolder));
    card.append(&row);
    column.append(&card);

    let width = size("settings-clamp");
    let clamp = adw::Clamp::builder()
        .maximum_size(width)
        .tightening_threshold(width)
        .child(&column)
        .build();
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&clamp));
    scroll.upcast()
}

fn heading(words: &str) -> gtk::Label {
    let heading = label(words, "group-title");
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    heading
}
