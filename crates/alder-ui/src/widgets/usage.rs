use alder_view::{Level, UsageRow};
use gtk4 as gtk;
use gtk4::prelude::*;

use super::meter::meter;
use super::sidebar::lead;
use super::{chip, metric, name};

fn column_box(figure: &alder_view::Figure) -> gtk::Box {
    let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    col.set_size_request(metric("usage-col-width"), -1);
    col.set_halign(gtk::Align::End);
    col.set_valign(gtk::Align::Center);
    let text = gtk::Label::new(Some(figure.text.as_str()));
    text.add_css_class("alder-fig");
    match figure.level {
        Level::Low => text.add_css_class("low"),
        Level::Normal => {}
        Level::High => text.add_css_class("high"),
    }
    text.set_xalign(1.0);
    col.append(&text);
    if let Some(sub) = &figure.sub {
        let l = gtk::Label::new(Some(sub.as_str()));
        l.add_css_class("alder-figsub");
        l.set_xalign(1.0);
        col.append(&l);
    }
    if let Some(m) = &figure.meter {
        col.append(&meter(m));
    }
    col
}

/// A row of a usage list: the lead, the title with its chip and detail, and a column for each
/// figure. `child` is the indented form under an expanded row.
pub fn usage_row(view: &UsageRow, child: bool) -> gtk::Widget {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, metric("usage-gap"));
    line.add_css_class("alder-usage");
    if child {
        line.add_css_class("child");
    }
    if let Some(l) = lead(&view.lead) {
        l.set_valign(gtk::Align::Center);
        line.append(&l);
    }
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_hexpand(true);
    words.set_valign(gtk::Align::Center);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, metric("row-pad") - 2);
    let title = gtk::Label::new(Some(view.title.as_str()));
    title.add_css_class("alder-utitle");
    title.set_xalign(0.0);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    head.append(&title);
    if let Some(c) = &view.chip {
        head.append(&chip(c));
    }
    words.append(&head);
    if let Some(d) = &view.detail {
        let l = gtk::Label::new(Some(d.as_str()));
        l.add_css_class("alder-udetail");
        l.set_xalign(0.0);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        words.append(&l);
    }
    line.append(&words);
    for f in &view.figures {
        line.append(&column_box(f));
    }
    name(&line, &view.label);
    line.upcast()
}
