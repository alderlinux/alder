//! A page Alder has not written: one row that opens KDE's module.

use std::rc::Rc;

use alder_settings_model::{Elsewhere, Event};
use alder_tokens::Tokens;
use libadwaita::gtk::prelude::*;
use libadwaita::{self as adw, gtk};

use crate::pages::{Send, focus_name, icon, name, text as label};

pub fn draw(page: &Elsewhere, tokens: &Tokens, send: &Send) -> gtk::Widget {
    let inside = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_hexpand(true);
    words.set_valign(gtk::Align::Center);
    words.append(&label(page.title.as_str(), "row-title"));
    let hint = label(page.hint.as_str(), "hint");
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
    row.set_widget_name(&focus_name("module"));
    name(&row, &page.label);
    let asked = Rc::clone(send);
    row.connect_clicked(move |_| asked(Event::OpenModule));
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("list");
    card.append(&row);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.add_css_class("page");
    column.add_css_class("alone");
    column.append(&card);
    let width = tokens
        .app("settings-clamp")
        .map_or(-1, |v| v.round() as i32);
    adw::Clamp::builder()
        .maximum_size(width)
        .tightening_threshold(width)
        .child(&column)
        .build()
        .upcast()
}
