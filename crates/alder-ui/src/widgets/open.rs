use std::rc::Rc;

use alder_view::{ActionId, Job, OpenIn, OpenItem, Readiness};
use gtk4 as gtk;
use gtk4::prelude::*;

use super::{metric, name};
use crate::text;

fn words(item: &OpenItem) -> String {
    match text::readiness(item.readiness) {
        Some(note) if item.readiness == Readiness::StartsGroveFirst => {
            format!("{} ({note})", text::job(item.job))
        }
        _ => text::job(item.job).to_owned(),
    }
}

/// The group as menu rows: a caption, then one row per handoff, in the order given.
pub fn open_in(view: &OpenIn, on_pick: impl Fn(&ActionId) + 'static) -> gtk::Widget {
    let on_pick: Rc<dyn Fn(&ActionId)> = Rc::new(on_pick);
    let menu = gtk::Box::new(gtk::Orientation::Vertical, metric("row-gap"));
    menu.add_css_class("alder-menu");
    if let Some(t) = &view.title {
        let cap = gtk::Label::new(Some(&t.as_str().to_uppercase()));
        cap.add_css_class("alder-pcap");
        cap.set_xalign(0.0);
        menu.append(&cap);
    }
    for item in &view.items {
        let row = gtk::Button::new();
        row.add_css_class("alder-mi");
        row.set_has_frame(false);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, metric("row-icon-gap"));
        line.append(&gtk::Label::new(Some(&words(item))));
        row.set_child(Some(&line));
        row.set_sensitive(item.readiness != Readiness::Unavailable);
        name(&row, &item.label);
        let (id, cb) = (item.id.clone(), Rc::clone(&on_pick));
        row.connect_clicked(move |_| cb(&id));
        menu.append(&row);
    }
    menu.upcast()
}

/// The same group as the header's row of buttons: the first is the primary one.
pub fn open_in_bar(view: &OpenIn, on_pick: impl Fn(&ActionId) + 'static) -> gtk::Widget {
    bar(view, on_pick, |item, _| {
        gtk::Label::new(Some(&words(item))).upcast()
    })
    .upcast()
}

/// The project row lets the toolkit choose the first label that fits. Only the
/// caption changes: the button, name and action stay put across a resize.
pub fn project_open_in_bar(
    view: &OpenIn,
    on_pick: impl Fn(&ActionId) + 'static,
    fit: impl Fn(&gtk::Label, &gtk::Label) -> gtk::Widget,
) -> gtk::Box {
    let full = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    let bar = bar(view, on_pick, |item, button| {
        button.set_tooltip_text(Some(&words(item)));
        let short = match item.job {
            Job::Terminal => "Terminal",
            Job::VsCode => "VS Code",
            Job::Editor | Job::ShowInFiles | Job::Monitor | Job::Groves => {
                return gtk::Label::new(Some(&words(item))).upcast();
            }
        };
        let long = gtk::Label::new(Some(text::job(item.job)));
        full.add_widget(&long);
        let caption = fit(&long, &gtk::Label::new(Some(short)));
        if item.readiness == Readiness::StartsGroveFirst
            && let Some(note) = text::readiness(item.readiness)
        {
            let lines = gtk::Box::new(gtk::Orientation::Vertical, 0);
            lines.append(&caption);
            let why = gtk::Label::new(Some(note));
            why.set_wrap(true);
            why.set_justify(gtk::Justification::Center);
            lines.append(&why);
            lines.upcast()
        } else {
            caption
        }
    });
    // Give both full labels the same threshold so they shorten together.
    bar.set_homogeneous(true);
    bar
}

fn bar(
    view: &OpenIn,
    on_pick: impl Fn(&ActionId) + 'static,
    caption: impl Fn(&OpenItem, &gtk::Button) -> gtk::Widget,
) -> gtk::Box {
    let on_pick: Rc<dyn Fn(&ActionId)> = Rc::new(on_pick);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, metric("dlg-act-gap"));
    for (i, item) in view.items.iter().enumerate() {
        let b = gtk::Button::new();
        b.set_has_frame(false);
        b.add_css_class("alder-btn");
        if i == 0 {
            b.add_css_class("primary");
        }
        b.set_child(Some(&caption(item, &b)));
        b.set_sensitive(item.readiness != Readiness::Unavailable);
        name(&b, &item.label);
        let (id, cb) = (item.id.clone(), Rc::clone(&on_pick));
        b.connect_clicked(move |_| cb(&id));
        bar.append(&b);
    }
    bar
}
