use std::rc::Rc;

use alder_view::{ActionId, Crumb, Header, HeaderForm, IconName, Label, Tool};
use gtk4 as gtk;
use gtk4::prelude::*;

use super::tab_bar::{TabBarCallbacks, tab_bar};
use super::{WindowAction, icon, metric, name};

fn tool(t: &Tool, on_action: &Rc<dyn Fn(&ActionId)>) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_has_frame(false);
    button.add_css_class("alder-tool");
    button.set_valign(gtk::Align::Center);
    match &t.action.icon {
        Some(i) => button.set_child(Some(&icon(i))),
        None => button.set_label(t.action.text.as_str()),
    }
    if t.active {
        button.add_css_class("on");
    }
    button.set_sensitive(t.action.enabled);
    name(&button, &t.action.label);
    let id = t.action.id.clone();
    let cb = Rc::clone(on_action);
    button.connect_clicked(move |_| cb(&id));
    button
}

fn crumb(c: &Crumb, current: bool, index: usize, on_crumb: &Rc<dyn Fn(usize)>) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_has_frame(false);
    button.add_css_class("alder-crumb");
    button.set_valign(gtk::Align::Center);
    if current {
        button.add_css_class("cur");
    }
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, metric("crumb-gap"));
    if let Some(i) = &c.icon {
        inner.append(&icon(i));
    }
    inner.append(&gtk::Label::new(Some(c.text.as_str())));
    button.set_child(Some(&inner));
    name(&button, &c.label);
    let cb = Rc::clone(on_crumb);
    button.connect_clicked(move |_| cb(index));
    button
}

fn path_field(crumbs: &[Crumb], on_crumb: &Rc<dyn Fn(usize)>) -> gtk::Box {
    let field = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    field.add_css_class("alder-pathbar");
    field.set_hexpand(true);
    field.set_valign(gtk::Align::Center);
    let last = crumbs.len().saturating_sub(1);
    for (i, c) in crumbs.iter().enumerate() {
        if i > 0
            && let Ok(chevron) = IconName::new("chevron-right")
        {
            let sep = icon(&chevron);
            sep.add_css_class("alder-sep");
            sep.set_pixel_size(metric("icon-sm"));
            field.append(&sep);
        }
        field.append(&crumb(c, i == last, i, on_crumb));
    }
    field
}

/// The standard three window control buttons (minimise, maximise, close), separated from
/// trailing header tools by `.alder-rule`.
pub fn window_buttons(on_window: impl Fn(WindowAction) + 'static) -> gtk::Box {
    let on_window: Rc<dyn Fn(WindowAction)> = Rc::new(on_window);
    window_buttons_rc(&on_window)
}

fn window_buttons_rc(on_window: &Rc<dyn Fn(WindowAction)>) -> gtk::Box {
    let group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    group.add_css_class("alder-wcs");
    for (glyph, label, action) in [
        ("minus", "Minimise", WindowAction::Minimize),
        ("square", "Maximise or restore", WindowAction::Maximize),
        ("x", "Close window", WindowAction::Close),
    ] {
        let Ok(glyph) = IconName::new(glyph) else {
            continue;
        };
        let button = gtk::Button::new();
        button.set_has_frame(false);
        button.add_css_class("alder-wc");
        button.set_valign(gtk::Align::Center);
        let image = icon(&glyph);
        image.set_pixel_size(metric("icon-sm"));
        button.set_child(Some(&image));
        button.update_property(&[gtk::accessible::Property::Label(label)]);
        button.set_tooltip_text(Some(label));
        let cb = Rc::clone(on_window);
        button.connect_clicked(move |_| cb(action));
        group.append(&button);
    }
    group
}

/// An app window's header bar: buttons, the title, path field or tab strip, more buttons, a rule,
/// and the three window buttons. `on_action` hears a button's [`ActionId`]; `on_crumb` the index
/// of the path step pressed; `on_window` the window buttons.
pub fn header(
    view: &Header,
    on_action: impl Fn(&ActionId) + 'static,
    on_crumb: impl Fn(usize) + 'static,
    on_window: impl Fn(WindowAction) + 'static,
) -> gtk::Widget {
    let on_action: Rc<dyn Fn(&ActionId)> = Rc::new(on_action);
    let tabs = TabBarCallbacks {
        on_select: Rc::clone(&on_action),
        on_close: Rc::clone(&on_action),
        on_new: None,
    };
    build_header(
        view,
        on_action,
        Rc::new(on_crumb),
        Some(tabs),
        Rc::new(on_window),
    )
}

/// Like [`header`], with explicit tab select/close/new callbacks for [`HeaderForm::Tabs`].
pub fn header_with_tabs(
    view: &Header,
    on_action: impl Fn(&ActionId) + 'static,
    on_crumb: impl Fn(usize) + 'static,
    tabs: TabBarCallbacks,
    on_window: impl Fn(WindowAction) + 'static,
) -> gtk::Widget {
    build_header(
        view,
        Rc::new(on_action),
        Rc::new(on_crumb),
        Some(tabs),
        Rc::new(on_window),
    )
}

fn build_header(
    view: &Header,
    on_action: Rc<dyn Fn(&ActionId)>,
    on_crumb: Rc<dyn Fn(usize)>,
    tabs_cb: Option<TabBarCallbacks>,
    on_window: Rc<dyn Fn(WindowAction)>,
) -> gtk::Widget {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, metric("header-gap"));
    bar.add_css_class("alder-header");
    for t in &view.leading {
        bar.append(&tool(t, &on_action));
    }
    match &view.form {
        HeaderForm::Title(text) => {
            let title = gtk::Label::new(Some(text.as_str()));
            title.add_css_class("alder-title");
            title.set_xalign(0.0);
            title.set_hexpand(true);
            bar.append(&title);
        }
        HeaderForm::Path(crumbs) => bar.append(&path_field(crumbs, &on_crumb)),
        HeaderForm::Tabs(tabs) => {
            if let Ok(list_label) = Label::new("Tabs") {
                let cb = tabs_cb.unwrap_or_else(|| TabBarCallbacks {
                    on_select: Rc::clone(&on_action),
                    on_close: Rc::clone(&on_action),
                    on_new: None,
                });
                bar.append(&tab_bar(tabs, &list_label, false, cb));
            }
        }
    }
    for t in &view.trailing {
        bar.append(&tool(t, &on_action));
    }
    let rule = gtk::Box::new(gtk::Orientation::Vertical, 0);
    rule.add_css_class("alder-rule");
    rule.set_valign(gtk::Align::Center);
    bar.append(&rule);
    bar.append(&window_buttons_rc(&on_window));
    bar.upcast()
}
