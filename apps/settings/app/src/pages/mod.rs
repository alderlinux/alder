//! The one place a page meets the window: its module here and its arm in [`content`].
//!
//! A control that should keep the focus across a redraw is named with [`focus_name`].

mod about;
mod appearance;
mod elsewhere;

use std::rc::Rc;

use alder_settings_model::{Body, Event};
use alder_tokens::Tokens;
use alder_ui::widgets;
use alder_view::{IconName, Label};
use libadwaita as adw;
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;

use crate::bluetooth_page;
use crate::displays_page;
use crate::network_page;
use crate::power_page;
use crate::sound_page;

/// Hands an event to the app.
pub type Send = Rc<dyn Fn(Event)>;

/// What a focusable control's widget name starts with.
pub const FOCUS: &str = "ctl-";

/// The widget name of a page's scrolling column, so its place survives a redraw.
pub const SCROLL: &str = "page-scroll";

/// The widget name of a control, unique within its page.
pub fn focus_name(id: &str) -> String {
    format!("{FOCUS}{id}")
}

/// The page under the header, and the Sound page's hold on its own widgets.
pub fn content(
    body: &Body,
    tokens: &Tokens,
    send: &Send,
) -> (gtk::Widget, Option<sound_page::Live>) {
    let widget = match body {
        Body::Appearance(page) => appearance::draw(page, tokens, send),
        Body::About(page) => about::draw(page, tokens, send),
        Body::Elsewhere(page) => elsewhere::draw(page, tokens, send),
        Body::Sound(page) => {
            let (widget, live) = sound_page::build(page, tokens, send);
            return (widget, Some(live));
        }
        Body::Bluetooth(page) => bluetooth_page::build(page, tokens, send),
        Body::Network(page) => network_page::build(page, tokens, send),
        Body::Power(page) => power_page::build(page, tokens, send),
        Body::Displays(page) => displays_page::build(page, tokens, send),
        Body::Empty(empty) => widgets::empty_state(empty, |_| {}),
    };
    (widget, None)
}

/// A name for assistive technology.
pub fn name(widget: &impl IsA<gtk::Accessible>, label: &Label) {
    widget.update_property(&[gtk::accessible::Property::Label(label.as_str())]);
}

pub fn icon(name: &str) -> gtk::Widget {
    IconName::new(name).map_or_else(
        |_| gtk::Image::new().upcast(),
        |n| widgets::icon(&n).upcast(),
    )
}

pub fn text(words: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(words));
    label.set_xalign(0.0);
    label.add_css_class(class);
    label
}

pub fn group(column: &gtk::Box, title: &str, first: bool) {
    let heading = text(title, "group-title");
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    if first {
        heading.add_css_class("first");
    }
    column.append(&heading);
}

/// The mark in a chosen radio: smaller than the circle it sits in.
pub fn check(tokens: &Tokens) -> gtk::Widget {
    let size =
        tokens.app("radio").unwrap_or_default() - tokens.space("1").unwrap_or_default() * 1.5;
    let mark = icon("check");
    if let Some(image) = mark.downcast_ref::<gtk::Image>() {
        image.set_pixel_size(size.round() as i32);
    }
    mark
}

/// A page's column: centred, as wide as the clamp.
pub fn column(tokens: &Tokens) -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.add_css_class("page");
    column.set_halign(gtk::Align::Center);
    column.set_size_request(
        tokens
            .app("settings-clamp")
            .map_or(-1, |v| v.round() as i32),
        -1,
    );
    column
}

/// The column under the header, scrolling when the window is too short for it.
pub fn scrolled(column: &gtk::Box, tokens: &Tokens) -> gtk::Widget {
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_widget_name(SCROLL);
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_vexpand(true);
    let width = tokens
        .app("settings-clamp")
        .map_or(-1, |v| v.round() as i32);
    let clamp = adw::Clamp::builder()
        .maximum_size(width)
        .tightening_threshold(width)
        .child(column)
        .build();
    scroll.set_child(Some(&clamp));
    scroll.upcast()
}
