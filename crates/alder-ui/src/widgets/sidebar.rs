use std::rc::Rc;

use alder_view::{ActionId, Lead, Row, RowId, Sidebar, Tone, Trailing};
use gtk4 as gtk;
use gtk4::prelude::*;

use super::{icon, metric, name};

fn tone_class(tone: Tone) -> &'static str {
    match tone {
        Tone::Neutral => "neutral",
        Tone::Ok => "ok",
        Tone::Warn => "warn",
        Tone::Danger => "danger",
        Tone::Info => "info",
        Tone::Accent => "accent",
    }
}

pub(super) fn lead(l: &Lead) -> Option<gtk::Widget> {
    match l {
        Lead::None => None,
        Lead::Icon(i) => Some(icon(i).upcast()),
        Lead::App(i) => {
            let image = gtk::Image::from_icon_name(i.as_str());
            image.set_pixel_size(metric("app-icon"));
            Some(image.upcast())
        }
        Lead::Grove(m, dye) => Some(super::monogram(*m, *dye, super::MonogramSize::Row)),
    }
}

fn trailing(t: &Trailing, on_action: &Rc<dyn Fn(&ActionId)>) -> Option<gtk::Widget> {
    match t {
        Trailing::None => None,
        Trailing::Text(text) => {
            let l = gtk::Label::new(Some(text.as_str()));
            l.add_css_class("alder-tail");
            l.set_valign(gtk::Align::Center);
            Some(l.upcast())
        }
        Trailing::Count(n) => {
            let l = gtk::Label::new(Some(&n.to_string()));
            l.add_css_class("alder-badge");
            l.set_valign(gtk::Align::Center);
            Some(l.upcast())
        }
        Trailing::Dot(tone) => {
            let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            dot.add_css_class("alder-dot");
            dot.add_css_class(tone_class(*tone));
            dot.set_valign(gtk::Align::Center);
            Some(dot.upcast())
        }
        Trailing::Busy => {
            let spinner = gtk::Spinner::new();
            spinner.set_spinning(true);
            Some(spinner.upcast())
        }
        Trailing::Action(a) => {
            let button = gtk::Button::new();
            button.set_has_frame(false);
            button.add_css_class("alder-tool");
            button.set_valign(gtk::Align::Center);
            match &a.icon {
                Some(i) => button.set_child(Some(&icon(i))),
                None => button.set_label(a.text.as_str()),
            }
            button.set_sensitive(a.enabled);
            name(&button, &a.label);
            let id = a.id.clone();
            let cb = Rc::clone(on_action);
            button.connect_clicked(move |_| cb(&id));
            Some(button.upcast())
        }
    }
}

fn row(
    r: &Row,
    selected: bool,
    on_select: &Rc<dyn Fn(&RowId)>,
    on_action: &Rc<dyn Fn(&ActionId)>,
) -> gtk::Widget {
    let button = gtk::Button::new();
    button.set_has_frame(false);
    button.add_css_class("alder-row");
    if selected {
        button.add_css_class("on");
    }
    if !r.enabled {
        button.add_css_class("disabled");
        button.set_sensitive(false);
    }
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, metric("row-icon-gap"));
    if let Some(w) = lead(&r.lead) {
        inner.append(&w);
    }
    let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    let title = gtk::Label::new(Some(r.title.as_str()));
    title.set_xalign(0.0);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    text.append(&title);
    if let Some(sub) = &r.subtitle {
        let s = gtk::Label::new(Some(sub.as_str()));
        s.set_xalign(0.0);
        s.add_css_class("alder-tail");
        text.append(&s);
    }
    inner.append(&text);
    // A trailing button is its own focus target, so it sits beside the row's button, not in it.
    let tail = trailing(&r.trailing, on_action);
    let nested = matches!(r.trailing, Trailing::Action(_));
    if !nested && let Some(t) = &tail {
        inner.append(t);
    }
    button.set_child(Some(&inner));
    name(&button, &r.label);
    button.update_state(&[gtk::accessible::State::Selected(Some(selected))]);
    let id = r.id.clone();
    let cb = Rc::clone(on_select);
    button.connect_clicked(move |_| cb(&id));
    if !nested {
        return button.upcast();
    }
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    button.set_hexpand(true);
    line.append(&button);
    if let Some(t) = &tail {
        line.append(t);
    }
    line.upcast()
}

/// A navigation column from its view. `on_select` hears the id of the row pressed, `on_action`
/// the id of a row's trailing button.
pub fn sidebar(
    view: &Sidebar,
    on_select: impl Fn(&RowId) + 'static,
    on_action: impl Fn(&ActionId) + 'static,
) -> gtk::Widget {
    build(view, on_select, on_action, None)
}

/// Wraps a row so a secondary click on it, or Menu or Shift+F10 with it focused, calls `menu`
/// with the row's id and the wrapper to anchor a popover on. A disabled row is wrapped too: the
/// click reaches the wrapper when the row itself is insensitive.
fn with_menu(row: gtk::Widget, id: &RowId, menu: &Menu) -> gtk::Widget {
    let wrapper = gtk::Box::new(gtk::Orientation::Vertical, 0);
    wrapper.append(&row);
    let click = gtk::GestureClick::new();
    click.set_button(gtk4::gdk::BUTTON_SECONDARY);
    let (cb, key, target) = (Rc::clone(menu), id.clone(), wrapper.downgrade());
    click.connect_pressed(move |gesture, _, _, _| {
        if let Some(w) = target.upgrade()
            && cb(&key, w.upcast_ref())
        {
            gesture.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    wrapper.add_controller(click);
    let keys = gtk::EventControllerKey::new();
    let (cb, key, target) = (Rc::clone(menu), id.clone(), wrapper.downgrade());
    keys.connect_key_pressed(move |_, key_val, _, mods| {
        let shift_f10 =
            key_val == gtk4::gdk::Key::F10 && mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
        if (key_val == gtk4::gdk::Key::Menu || shift_f10)
            && let Some(w) = target.upgrade()
            && cb(&key, w.upcast_ref())
        {
            return gtk4::glib::Propagation::Stop;
        }
        gtk4::glib::Propagation::Proceed
    });
    wrapper.add_controller(keys);
    wrapper.upcast()
}

/// [`sidebar`] where `menu` is also asked for a row's context menu; it returns whether the row
/// has one.
pub fn sidebar_with_menu(
    view: &Sidebar,
    on_select: impl Fn(&RowId) + 'static,
    on_action: impl Fn(&ActionId) + 'static,
    menu: impl Fn(&RowId, &gtk::Widget) -> bool + 'static,
) -> gtk::Widget {
    build(view, on_select, on_action, Some(Rc::new(menu)))
}

type Menu = Rc<dyn Fn(&RowId, &gtk::Widget) -> bool>;

fn build(
    view: &Sidebar,
    on_select: impl Fn(&RowId) + 'static,
    on_action: impl Fn(&ActionId) + 'static,
    menu: Option<Menu>,
) -> gtk::Widget {
    let on_select: Rc<dyn Fn(&RowId)> = Rc::new(on_select);
    let on_action: Rc<dyn Fn(&ActionId)> = Rc::new(on_action);
    let side = gtk::Box::new(gtk::Orientation::Vertical, 0);
    side.add_css_class("alder-side");
    side.set_hexpand(false);
    name(&side, view.label());
    let mut first = true;
    if let Some(brand) = view.brand() {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, metric("row-icon-gap"));
        line.add_css_class("alder-brand");
        let image = gtk::Image::from_icon_name(brand.icon.as_str());
        image.set_pixel_size(metric("app-icon"));
        line.append(&image);
        line.append(&gtk::Label::new(Some(brand.title.as_str())));
        side.append(&line);
        first = false;
    }
    for section in view.sections() {
        if let Some(h) = &section.heading {
            let caption = gtk::Label::new(Some(&h.as_str().to_uppercase()));
            caption.add_css_class("alder-caption");
            if first {
                caption.add_css_class("first");
            }
            caption.set_xalign(0.0);
            side.append(&caption);
        }
        first = false;
        for r in &section.rows {
            let line = row(r, view.selected() == Some(&r.id), &on_select, &on_action);
            side.append(&match &menu {
                Some(menu) => with_menu(line, &r.id, menu),
                None => line,
            });
        }
    }
    side.upcast()
}
