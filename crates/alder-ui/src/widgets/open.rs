use std::rc::Rc;

use alder_view::{ActionId, Job, OpenIn, OpenItem, OpenWith, Readiness};
use gtk4 as gtk;
use gtk4::prelude::*;

use super::sidebar::lead;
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

/// The Open with dialog. `on_query` hears the search field, `on_select` a row, `on_always` the
/// switch; `on_open` gets the chosen offer and the switch's state, `on_cancel` is Cancel. It
/// launches nothing.
pub fn open_with(
    view: &OpenWith,
    on_query: impl Fn(&str) + 'static,
    on_select: impl Fn(&ActionId) + 'static,
    on_always: impl Fn(bool) + 'static,
    on_open: impl Fn(&ActionId, bool) + 'static,
    on_cancel: impl Fn() + 'static,
) -> gtk::Widget {
    let on_select: Rc<dyn Fn(&ActionId)> = Rc::new(on_select);
    let dialog = gtk::Box::new(gtk::Orientation::Vertical, 0);
    dialog.add_css_class("alder-dlg");
    dialog.add_css_class("alder-ow");
    name(&dialog, &view.label);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    head.add_css_class("alder-dh");
    let title = gtk::Label::new(Some(view.title.as_str()));
    title.set_hexpand(true);
    head.append(&title);
    dialog.append(&head);

    let body = gtk::Box::new(gtk::Orientation::Vertical, metric("dlg-side-gap"));
    body.add_css_class("alder-db");
    let field = gtk::SearchEntry::new();
    field.set_text(view.query.as_str());
    field.set_placeholder_text(Some(view.placeholder.as_str()));
    name(&field, &view.search_label);
    field.connect_search_changed(move |f| on_query(f.text().as_str()));
    body.append(&field);
    for group in &view.groups {
        let heading = gtk::Box::new(gtk::Orientation::Horizontal, metric("row-pad"));
        let h = gtk::Label::new(Some(group.heading.as_str()));
        h.add_css_class("alder-ogh");
        heading.append(&h);
        if let Some(n) = &group.note {
            let note = gtk::Label::new(Some(n.as_str()));
            note.add_css_class("alder-psub");
            heading.append(&note);
        }
        body.append(&heading);
        for offer in &group.offers {
            let row = gtk::Button::new();
            row.add_css_class("alder-li");
            row.set_has_frame(false);
            let line = gtk::Box::new(gtk::Orientation::Horizontal, metric("pal-row-gap"));
            if let Some(l) = lead(&offer.lead) {
                l.set_valign(gtk::Align::Center);
                line.append(&l);
            }
            let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
            words.set_hexpand(true);
            words.set_valign(gtk::Align::Center);
            let n = gtk::Label::new(Some(offer.name.as_str()));
            n.add_css_class("alder-ptitle");
            n.set_xalign(0.0);
            words.append(&n);
            if let Some(d) = &offer.detail {
                let l = gtk::Label::new(Some(d.as_str()));
                l.add_css_class("alder-psub");
                l.set_xalign(0.0);
                words.append(&l);
            }
            line.append(&words);
            if view.selected.as_ref() == Some(&offer.id) {
                row.add_css_class("on");
                line.append(&icon_check());
            }
            row.set_child(Some(&line));
            name(&row, &offer.label);
            let (id, cb) = (offer.id.clone(), Rc::clone(&on_select));
            row.connect_clicked(move |_| cb(&id));
            body.append(&row);
        }
    }
    if let Some((id, text, label)) = &view.other {
        let row = gtk::Button::new();
        row.add_css_class("alder-li");
        row.set_has_frame(false);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, metric("pal-row-gap"));
        let t = gtk::Label::new(Some(text.as_str()));
        t.set_hexpand(true);
        t.set_xalign(0.0);
        line.append(&t);
        line.append(&super::icons::named("chevron-right"));
        row.set_child(Some(&line));
        name(&row, label);
        let (id, cb) = (id.clone(), Rc::clone(&on_select));
        row.connect_clicked(move |_| cb(&id));
        body.append(&row);
    }
    dialog.append(&body);

    let always_on = Rc::new(std::cell::Cell::new(
        view.always.as_ref().is_some_and(|a| a.on),
    ));
    let foot = gtk::Box::new(gtk::Orientation::Horizontal, metric("dlg-act-gap"));
    foot.add_css_class("alder-da");
    if let Some(a) = &view.always {
        let sw = gtk::Switch::new();
        sw.set_active(a.on);
        sw.set_valign(gtk::Align::Center);
        name(&sw, &a.label);
        let flag = Rc::clone(&always_on);
        sw.connect_active_notify(move |s| {
            flag.set(s.is_active());
            on_always(s.is_active());
        });
        foot.append(&sw);
        let l = gtk::Label::new(Some(a.text.as_str()));
        l.add_css_class("alder-psub");
        l.set_hexpand(true);
        l.set_xalign(0.0);
        foot.append(&l);
    } else {
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        foot.append(&spacer);
    }
    let cancel = gtk::Button::with_label(view.cancel.as_str());
    cancel.add_css_class("alder-btn");
    cancel.set_has_frame(false);
    cancel.connect_clicked(move |_| on_cancel());
    foot.append(&cancel);
    let open = gtk::Button::with_label(view.open.as_str());
    open.add_css_class("alder-btn");
    open.add_css_class("primary");
    open.set_has_frame(false);
    open.set_sensitive(view.selected.is_some());
    let chosen = view.selected.clone();
    open.connect_clicked(move |_| {
        if let Some(id) = &chosen {
            on_open(id, always_on.get());
        }
    });
    foot.append(&open);
    dialog.append(&foot);
    dialog.upcast()
}

fn icon_check() -> gtk::Widget {
    super::icons::named("check").upcast()
}
