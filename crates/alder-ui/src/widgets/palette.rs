use std::rc::Rc;

use alder_view::{ActionId, Hint, Keycap, Palette, PaletteEntry};
use gtk4 as gtk;
use gtk4::prelude::*;

use super::sidebar::lead;
use super::{chip, metric, name};

/// One key as printed on a keycap.
pub fn keycap(view: &Keycap) -> gtk::Widget {
    let key = gtk::Label::new(Some(view.as_str()));
    key.add_css_class("alder-key");
    key.set_valign(gtk::Align::Center);
    key.upcast()
}

/// A chord as the keycaps in a row.
pub fn keycaps(keys: &[Keycap]) -> gtk::Widget {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, metric("key-gap"));
    line.set_valign(gtk::Align::Center);
    for k in keys {
        line.append(&keycap(k));
    }
    line.upcast()
}

fn entry_row(e: &PaletteEntry, on: bool, on_activate: &Rc<dyn Fn(&ActionId)>) -> gtk::Widget {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, metric("pal-row-gap"));
    line.add_css_class("alder-pi");
    line.add_css_class(if e.enabled { "enabled" } else { "off" });
    if on {
        line.add_css_class("on");
    }
    if let Some(l) = lead(&e.lead) {
        l.set_valign(gtk::Align::Center);
        line.append(&l);
    }
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_hexpand(true);
    words.set_valign(gtk::Align::Center);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, metric("row-pad") - 2);
    // The title in runs, so the matched letters can take the accent by CSS class.
    let title = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    title.add_css_class("alder-ptitle");
    for (run, hit) in e.marks.runs(e.title.as_str()) {
        let part = gtk::Label::new(Some(run));
        if hit {
            part.add_css_class("alder-mark");
        }
        title.append(&part);
    }
    head.append(&title);
    if let Some(c) = &e.chip {
        head.append(&chip(c));
    }
    words.append(&head);
    if let Some(s) = &e.subtitle {
        let l = gtk::Label::new(Some(s.as_str()));
        l.add_css_class("alder-psub");
        l.set_xalign(0.0);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        words.append(&l);
    }
    line.append(&words);
    if !e.keys.is_empty() {
        line.append(&keycaps(&e.keys));
    }
    name(&line, &e.label);
    if e.enabled {
        let click = gtk::GestureClick::new();
        let id = e.id.clone();
        let cb = Rc::clone(on_activate);
        click.connect_released(move |_, _, _, _| cb(&id));
        line.add_controller(click);
    }
    line.upcast()
}

fn footer(hints: &[Hint]) -> gtk::Widget {
    let foot = gtk::Box::new(gtk::Orientation::Horizontal, metric("pal-foot-gap"));
    foot.add_css_class("alder-pfoot");
    for h in hints {
        let one = gtk::Box::new(gtk::Orientation::Horizontal, metric("key-gap") + 1);
        one.set_valign(gtk::Align::Center);
        one.append(&keycaps(&h.keys));
        one.append(&gtk::Label::new(Some(h.text.as_str())));
        foot.append(&one);
    }
    foot.upcast()
}

/// The entry before or after `selected` that can be run, or the first or last if nothing is
/// chosen. Stops at the ends.
fn step(view: &Palette, down: bool) -> Option<ActionId> {
    let runnable: Vec<&PaletteEntry> = view
        .groups
        .iter()
        .flat_map(|g| g.entries.iter())
        .filter(|e| e.enabled)
        .collect();
    let at = view
        .selected
        .as_ref()
        .and_then(|s| runnable.iter().position(|e| &e.id == s));
    let next = match (at, down) {
        (None, true) => 0,
        (None, false) => runnable.len().checked_sub(1)?,
        (Some(i), true) => (i + 1).min(runnable.len().checked_sub(1)?),
        (Some(i), false) => i.saturating_sub(1),
    };
    runnable.get(next).map(|e| e.id.clone())
}

/// The command palette: a field, ranked groups, the chosen entry and a footer. Focus stays in the
/// field; the arrow keys, Enter and Escape are read there. `on_query` hears every edit,
/// `on_select` an arrow key or the pointer's choice, `on_activate` Enter or a click, `on_dismiss`
/// Escape. The app answers by building a new view.
pub fn palette(
    view: &Palette,
    on_query: impl Fn(&str) + 'static,
    on_select: impl Fn(&ActionId) + 'static,
    on_activate: impl Fn(&ActionId) + 'static,
    on_dismiss: impl Fn() + 'static,
) -> gtk::Widget {
    let on_select: Rc<dyn Fn(&ActionId)> = Rc::new(on_select);
    let on_activate: Rc<dyn Fn(&ActionId)> = Rc::new(on_activate);
    let on_dismiss: Rc<dyn Fn()> = Rc::new(on_dismiss);
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    whole.add_css_class("alder-pal");
    // Clip to the rounded corners. GTK's CSS has no `overflow` property (#725), so it is set here.
    whole.set_overflow(gtk::Overflow::Hidden);
    name(&whole, &view.label);

    let field = gtk::Entry::new();
    field.add_css_class("alder-pal-field");
    field.set_text(view.query.as_str());
    field.set_placeholder_text(Some(view.placeholder.as_str()));
    name(&field, &view.field_label);
    // The field takes focus when the window shows, and GTK selects its text then: put the caret
    // at the end instead, so the next key adds to the query rather than replacing it.
    let weak = field.downgrade();
    field.connect_map(move |_| {
        let weak = weak.clone();
        gtk::glib::idle_add_local_once(move || {
            if let Some(f) = weak.upgrade() {
                f.grab_focus_without_selecting();
            }
        });
    });
    field.connect_changed(move |f| on_query(f.text().as_str()));
    let chosen = view.selected.clone();
    let cb = Rc::clone(&on_activate);
    field.connect_activate(move |_| {
        if let Some(id) = &chosen {
            cb(id);
        }
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let down = step(view, true);
    let up = step(view, false);
    let sel = Rc::clone(&on_select);
    let esc = Rc::clone(&on_dismiss);
    keys.connect_key_pressed(move |_, key, _, _| {
        let target = match key {
            gtk::gdk::Key::Down => down.as_ref(),
            gtk::gdk::Key::Up => up.as_ref(),
            gtk::gdk::Key::Escape => {
                esc();
                return gtk::glib::Propagation::Stop;
            }
            _ => return gtk::glib::Propagation::Proceed,
        };
        if let Some(id) = target {
            sel(id);
        }
        gtk::glib::Propagation::Stop
    });
    field.add_controller(keys);
    whole.append(&field);

    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.add_css_class("alder-pal-list");
    for group in &view.groups {
        if let Some(c) = &group.caption {
            let cap = gtk::Label::new(Some(&c.as_str().to_uppercase()));
            cap.add_css_class("alder-pcap");
            cap.set_xalign(0.0);
            list.append(&cap);
        }
        for e in &group.entries {
            let on = view.selected.as_ref() == Some(&e.id);
            list.append(&entry_row(e, on, &on_activate));
        }
    }
    list.set_visible(!view.groups.is_empty());
    whole.append(&list);
    if !view.hints.is_empty() {
        whole.append(&footer(&view.hints));
    }
    whole.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_view::{Label, Lead, PaletteGroup, Text};

    fn entry(id: &str, enabled: bool) -> Result<PaletteEntry, alder_view::ViewError> {
        Ok(PaletteEntry {
            id: ActionId::new(id)?,
            lead: Lead::None,
            title: Text::new(id),
            marks: alder_view::Marks::none(),
            subtitle: None,
            chip: None,
            keys: vec![],
            label: Label::new(id)?,
            enabled,
        })
    }

    fn view(selected: Option<&str>) -> Result<Palette, alder_view::ViewError> {
        Palette::new(
            Label::new("Palette")?,
            Label::new("Query")?,
            Text::new(""),
            Text::new(""),
            vec![PaletteGroup {
                caption: None,
                entries: vec![entry("a", true)?, entry("b", false)?, entry("c", true)?],
            }],
            selected.map(ActionId::new).transpose()?,
            vec![],
        )
    }

    fn id(v: Option<ActionId>) -> Option<String> {
        v.map(|i| i.as_str().to_owned())
    }

    #[test]
    fn arrows_walk_the_runnable_entries_and_stop_at_the_ends() -> Result<(), alder_view::ViewError>
    {
        assert_eq!(id(step(&view(None)?, true)).as_deref(), Some("a"));
        assert_eq!(id(step(&view(None)?, false)).as_deref(), Some("c"));
        assert_eq!(id(step(&view(Some("a"))?, true)).as_deref(), Some("c"));
        assert_eq!(id(step(&view(Some("c"))?, true)).as_deref(), Some("c"));
        assert_eq!(id(step(&view(Some("a"))?, false)).as_deref(), Some("a"));
        Ok(())
    }
}
