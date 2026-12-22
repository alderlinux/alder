//! The Appearance page as widgets: a function of the model's view. It keeps nothing. Also the
//! pieces every page is built from.

use std::rc::Rc;

use alder_settings_model::{self as model, Appearance, Change, Event};
use alder_tokens::Tokens;
use alder_ui::widgets;
use alder_view::{ActionId, IconName, Label};
use libadwaita as adw;
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;

use crate::preview;

/// Hands an event to the app.
pub type Send = Rc<dyn Fn(Event)>;

/// What the banner's buttons ask for.
fn banner_event(id: &ActionId) -> Option<Event> {
    match id.as_str() {
        "open-editor" => Some(Event::OpenInEditor),
        "show-files" => Some(Event::ShowInFiles),
        _ => None,
    }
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

/// A row of a card: a title over an optional line, and what stands at its end.
fn line(title: &str, hint: Option<&str>, end: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("list-row");
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_valign(gtk::Align::Center);
    words.set_hexpand(true);
    words.append(&text(title, "row-title"));
    if let Some(hint) = hint {
        let hint = text(hint, "hint");
        hint.set_wrap(true);
        words.append(&hint);
    }
    row.append(&words);
    end.set_valign(gtk::Align::Center);
    row.append(end);
    row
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

fn styles(page: &Appearance, tokens: &Tokens, send: &Send) -> gtk::Box {
    let accent = page
        .accent
        .swatches
        .iter()
        .find(|s| s.chosen)
        .map_or("", |s| s.accent.as_str());
    let cards = gtk::Box::new(
        gtk::Orientation::Horizontal,
        tokens.space("3").map_or(0, |v| v.round() as i32),
    );
    cards.set_homogeneous(true);
    for card in &page.styles {
        let button = gtk::Button::builder()
            .accessible_role(gtk::AccessibleRole::Radio)
            .build();
        button.add_css_class("pick");
        if card.chosen {
            button.add_css_class("on");
        }
        button.set_widget_name(&format!("style-{}", card.style.word()));
        name(&button, &card.label);
        button.update_state(&[gtk::accessible::State::Checked(if card.chosen {
            gtk::AccessibleTristate::True
        } else {
            gtk::AccessibleTristate::False
        })]);
        let inside = gtk::Box::new(gtk::Orientation::Vertical, 0);
        inside.append(&preview::picture(tokens, card.preview, accent));
        let caption = gtk::Box::new(
            gtk::Orientation::Horizontal,
            tokens.space("2").map_or(0, |v| v.round() as i32),
        );
        caption.add_css_class("caption");
        let radio = gtk::CenterBox::new();
        radio.add_css_class("radio");
        radio.set_valign(gtk::Align::Center);
        if card.chosen {
            radio.add_css_class("on");
            radio.set_center_widget(Some(&check(tokens)));
        }
        caption.append(&radio);
        caption.append(&gtk::Label::new(Some(card.title.as_str())));
        if let Some(note) = &card.note {
            let note = text(note.as_str(), "note");
            note.set_hexpand(true);
            note.set_xalign(1.0);
            caption.append(&note);
        }
        inside.append(&caption);
        button.set_child(Some(&inside));
        let (send, style) = (Rc::clone(send), card.style);
        button.connect_clicked(move |_| send(Event::Choose(Change::Style(style))));
        cards.append(&button);
    }
    cards
}

fn accent(page: &Appearance, tokens: &Tokens, send: &Send) -> gtk::Box {
    let swatches = gtk::Box::new(
        gtk::Orientation::Horizontal,
        tokens.app("swatch-gap").map_or(0, |v| v.round() as i32),
    );
    for swatch in &page.accent.swatches {
        let button = gtk::Button::builder()
            .accessible_role(gtk::AccessibleRole::Radio)
            .valign(gtk::Align::Center)
            .build();
        button.add_css_class("swatch");
        button.add_css_class(&swatch.accent);
        button.set_widget_name(&format!("accent-{}", swatch.accent));
        name(&button, &swatch.label);
        if swatch.chosen {
            button.add_css_class("on");
            button.set_child(Some(&icon("check")));
        }
        let (send, chosen) = (Rc::clone(send), swatch.accent.clone());
        button.connect_clicked(move |_| send(Event::Choose(Change::Accent(chosen.clone()))));
        swatches.append(&button);
    }
    swatches.set_sensitive(!page.read_only);
    let row = line(
        page.accent.title.as_str(),
        Some(page.accent.hint.as_str()),
        &swatches,
    );
    row.add_css_class("list");
    row
}

fn surfaces(page: &Appearance, send: &Send) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("list");
    let switch = gtk::Switch::new();
    switch.set_active(page.frost.on);
    switch.set_widget_name("frost");
    name(&switch, &page.frost.label);
    switch.set_sensitive(!page.read_only);
    let asked = Rc::clone(send);
    switch.connect_state_set(move |_, on| {
        asked(Event::Choose(Change::Frost(on)));
        // The switch shows the file, which the next view carries.
        gtk::glib::Propagation::Stop
    });
    card.append(&line(
        page.frost.title.as_str(),
        Some(page.frost.hint.as_str()),
        &switch,
    ));
    let end = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    end.append(&text(page.wallpaper.value.as_str(), "value"));
    end.append(&icon("chevron-right"));
    let inside = line(page.wallpaper.title.as_str(), None, &end);
    inside.remove_css_class("list-row");
    let row = gtk::Button::new();
    row.add_css_class("list-row");
    row.set_child(Some(&inside));
    row.set_widget_name("wallpaper");
    name(&row, &page.wallpaper.label);
    row.set_sensitive(!page.read_only);
    let asked = Rc::clone(send);
    row.connect_clicked(move |_| asked(Event::OpenWallpaper));
    card.append(&row);
    card
}

/// The page under its header: the banner, then the three groups.
pub fn appearance(page: &model::Appearance, tokens: &Tokens, send: &Send) -> gtk::Widget {
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    if let Some(banner) = &page.banner {
        let send = Rc::clone(send);
        let strip = widgets::banner(banner, move |id| {
            if let Some(event) = banner_event(id) {
                send(event);
            }
        });
        // The kit's icon expands inside its square; the strip itself must not.
        strip.set_vexpand(false);
        whole.append(&strip);
    }
    let column = column(tokens);
    group(&column, "Style", true);
    let cards = styles(page, tokens, send);
    cards.set_sensitive(!page.read_only);
    column.append(&cards);
    group(&column, "Accent", false);
    column.append(&accent(page, tokens, send));
    group(&column, "Surfaces", false);
    column.append(&surfaces(page, send));
    whole.append(&scrolled(&column, tokens));
    whole.upcast()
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
