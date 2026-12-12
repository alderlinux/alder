use std::rc::Rc;

use alder_view::{Action, ActionId, Emphasis};
use gtk4 as gtk;
use gtk4::prelude::*;

use super::{icon, metric, name};

/// A button from an [`Action`]: its words (and icon), its emphasis, its accessible name. `small`
/// is the compact form the banners and the toast use.
pub fn button(action: &Action, small: bool, on_action: &Rc<dyn Fn(&ActionId)>) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_has_frame(false);
    button.add_css_class("alder-btn");
    button.set_valign(gtk::Align::Center);
    match action.emphasis {
        Emphasis::Plain => {}
        Emphasis::Primary => button.add_css_class("primary"),
        Emphasis::Danger => button.add_css_class("danger"),
    }
    if small {
        button.add_css_class("sm");
    }
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    if let Some(i) = &action.icon {
        let glyph = icon(i);
        glyph.set_pixel_size(metric("icon-sm"));
        inner.append(&glyph);
    }
    inner.append(&gtk::Label::new(Some(action.text.as_str())));
    button.set_child(Some(&inner));
    button.set_sensitive(action.enabled);
    name(&button, &action.label);
    let id = action.id.clone();
    let cb = Rc::clone(on_action);
    button.connect_clicked(move |_| cb(&id));
    button
}
