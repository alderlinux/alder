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
    set_button(&button, action);
    let id = action.id.clone();
    let cb = Rc::clone(on_action);
    button.connect_clicked(move |_| cb(&id));
    button
}

/// Shows `action` on a button made by [`button`]: its words, icon, whether it is enabled and its
/// accessible name. The widget stays, so a press that straddles an update still completes. The
/// callback keeps the id the button was made with, so only a button whose id never changes may
/// be updated this way (or one whose callback ignores the id).
pub fn set_button(button: &gtk::Button, action: &Action) {
    // Change the words in place whenever the shape is the same. A widget replaced under a still
    // pointer leaves the pointer's target dead until it moves, and the next press is lost; a
    // refresh replaced them ten times a second.
    let inner = button.child();
    let label = inner
        .as_ref()
        .and_then(|c| c.last_child())
        .and_then(|l| l.downcast::<gtk::Label>().ok());
    let had_icon = inner
        .as_ref()
        .and_then(|c| c.first_child())
        .is_some_and(|f| f.downcast_ref::<gtk::Label>().is_none());
    if let Some(label) = label
        && had_icon == action.icon.is_some()
    {
        if label.label().as_str() != action.text.as_str() {
            label.set_label(action.text.as_str());
            name(button, &action.label);
        }
        if button.is_sensitive() != action.enabled {
            button.set_sensitive(action.enabled);
        }
        return;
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
    name(button, &action.label);
}
