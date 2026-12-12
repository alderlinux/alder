use std::rc::Rc;

use alder_view::{Level, RowId, Sort, Table, UsageRow};
use gtk4 as gtk;
use gtk4::gio;
use gtk4::glib::BoxedAnyObject;
use gtk4::prelude::*;

use super::icons::named;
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

/// One line of the flattened table.
struct Entry {
    row: UsageRow,
    child: bool,
    has_children: bool,
    expanded: bool,
}

fn flatten(view: &Table) -> Vec<Entry> {
    let mut out = Vec::new();
    for top in &view.rows {
        out.push(Entry {
            row: top.row.clone(),
            child: false,
            has_children: !top.children.is_empty(),
            expanded: top.expanded,
        });
        if top.expanded {
            for c in &top.children {
                out.push(Entry {
                    row: c.clone(),
                    child: true,
                    has_children: false,
                    expanded: false,
                });
            }
        }
    }
    out
}

fn header(view: &Table, on_sort: &Rc<dyn Fn(usize)>) -> gtk::Widget {
    let head = gtk::Box::new(gtk::Orientation::Horizontal, metric("usage-gap"));
    head.add_css_class("alder-th");
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    head.append(&spacer);
    for (i, col) in view.columns.iter().enumerate() {
        let button = gtk::Button::new();
        button.add_css_class("alder-th-col");
        button.set_size_request(metric("usage-col-width"), -1);
        button.set_sensitive(col.sortable);
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 3);
        inner.set_halign(gtk::Align::End);
        let title = gtk::Label::new(Some(&col.title.as_str().to_uppercase()));
        inner.append(&title);
        if let Some(Sort { column, descending }) = view.sort
            && column == i
        {
            button.add_css_class("on");
            let arrow = named(if descending { "arrow-down" } else { "arrow-up" });
            arrow.set_pixel_size(metric("icon-sm") - 3);
            inner.append(&arrow);
        }
        button.set_child(Some(&inner));
        name(&button, &col.label);
        let cb = Rc::clone(on_sort);
        button.connect_clicked(move |_| cb(i));
        head.append(&button);
    }
    head.upcast()
}

/// A table of usage rows on GTK's list view, so a thousand rows scroll. `on_sort` hears a header
/// press (the column index), `on_toggle` the chevron of a row with children, `on_activate` a row
/// opened by a click or Enter. The app answers by building a new view.
pub fn table(
    view: &Table,
    on_sort: impl Fn(usize) + 'static,
    on_toggle: impl Fn(&RowId) + 'static,
    on_activate: impl Fn(&RowId) + 'static,
) -> gtk::Widget {
    let on_sort: Rc<dyn Fn(usize)> = Rc::new(on_sort);
    let on_toggle: Rc<dyn Fn(&RowId)> = Rc::new(on_toggle);
    let on_activate: Rc<dyn Fn(&RowId)> = Rc::new(on_activate);
    let store = gio::ListStore::new::<BoxedAnyObject>();
    for e in flatten(view) {
        store.append(&BoxedAnyObject::new(e));
    }
    let factory = gtk::SignalListItemFactory::new();
    let toggle = Rc::clone(&on_toggle);
    let selected = view.selected.clone();
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let Some(obj) = item.item().and_downcast::<BoxedAnyObject>() else {
            return;
        };
        let entry = obj.borrow::<Entry>();
        let row = usage_row(&entry.row, entry.child);
        let outer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        if selected.as_ref() == Some(&entry.row.id) {
            outer.add_css_class("selected");
        }
        if entry.has_children {
            let chev = gtk::Button::new();
            chev.add_css_class("alder-chev");
            chev.set_valign(gtk::Align::Center);
            let glyph = named(if entry.expanded {
                "chevron-down"
            } else {
                "chevron-right"
            });
            glyph.set_pixel_size(metric("icon-sm"));
            chev.set_child(Some(&glyph));
            let id = entry.row.id.clone();
            let cb = Rc::clone(&toggle);
            chev.connect_clicked(move |_| cb(&id));
            if let Ok(label) = alder_view::Label::new(entry.row.title.as_str()) {
                name(&chev, &label);
            }
            outer.append(&chev);
        } else {
            // Keeps every row's title in one column.
            let slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            slot.set_size_request(metric("usage-chev"), -1);
            outer.append(&slot);
        }
        row.set_hexpand(true);
        outer.append(&row);
        item.set_child(Some(&outer));
    });
    let model = gtk::NoSelection::new(Some(store));
    let list = gtk::ListView::new(Some(model.clone()), Some(factory));
    list.add_css_class("alder-rows");
    list.set_single_click_activate(true);
    let ids: Vec<RowId> = flatten(view).into_iter().map(|e| e.row.id).collect();
    list.connect_activate(move |_, position| {
        if let Some(id) = usize::try_from(position).ok().and_then(|p| ids.get(p)) {
            on_activate(id);
        }
    });
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&list));
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    whole.append(&header(view, &on_sort));
    whole.append(&scroll);
    name(&whole, &view.label);
    whole.upcast()
}
