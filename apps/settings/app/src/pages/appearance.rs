//! The Appearance page as widgets: a function of the model's view. It keeps nothing.

use std::rc::Rc;

use alder_settings_model::{self as model, Appearance, Change, Event, Wallpaper};
use alder_tokens::Tokens;
use alder_ui::widgets;
use alder_view::ActionId;
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;
use libadwaita::{gio, glib};

use crate::pages::{Send, check, column, focus_name, group, icon, name, scrolled, text};
use crate::preview;

/// What the banner's buttons ask for.
fn banner_event(id: &ActionId) -> Option<Event> {
    match id.as_str() {
        "open-editor" => Some(Event::OpenInEditor),
        "show-files" => Some(Event::ShowInFiles),
        _ => None,
    }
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
        button.set_widget_name(&focus_name(&format!("style-{}", card.style.word())));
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
        button.set_widget_name(&focus_name(&format!("accent-{}", swatch.accent)));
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
    switch.set_widget_name(&focus_name("frost"));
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
    card.append(&wallpaper(page, send));
    card
}

/// The words of a choice in the menu's action.
fn choice(wallpaper: &Wallpaper) -> &'static str {
    match wallpaper {
        Wallpaper::Automatic => "automatic",
        Wallpaper::Dawn => "dawn",
        Wallpaper::Dusk => "dusk",
        Wallpaper::Night => "night",
        Wallpaper::File(_) => "own",
    }
}

/// The wallpaper row, opening a menu: Fen's four and a picture of one's own.
fn wallpaper(page: &Appearance, send: &Send) -> gtk::MenuButton {
    let row = &page.wallpaper;
    let end = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    end.append(&text(row.value.as_str(), "value"));
    end.append(&icon("chevron-right"));
    let inside = line(row.title.as_str(), None, &end);
    inside.remove_css_class("list-row");

    let fen = gio::Menu::new();
    for item in &row.items {
        let entry = gio::MenuItem::new(Some(item.title.as_str()), None);
        entry.set_action_and_target_value(
            Some("wallpaper.fen"),
            Some(&choice(&item.wallpaper).to_variant()),
        );
        fen.append_item(&entry);
    }
    let own = gio::Menu::new();
    own.append(Some(row.own.as_str()), Some("wallpaper.own"));
    let menu = gio::Menu::new();
    menu.append_section(None, &fen);
    menu.append_section(None, &own);

    // The mark is on what shows now; a picture of one's own marks none of Fen's.
    let now = row
        .items
        .iter()
        .find(|item| item.chosen)
        .map_or("own", |item| choice(&item.wallpaper));
    let actions = gio::SimpleActionGroup::new();
    let pick =
        gio::SimpleAction::new_stateful("fen", Some(glib::VariantTy::STRING), &now.to_variant());
    let asked = Rc::clone(send);
    let offered: Vec<Wallpaper> = row.items.iter().map(|i| i.wallpaper.clone()).collect();
    pick.connect_activate(move |_, target| {
        let word = target.and_then(glib::Variant::str);
        if let Some(chosen) = offered.iter().find(|w| word == Some(choice(w))) {
            asked(Event::Choose(Change::Wallpaper(chosen.clone())));
        }
    });
    actions.add_action(&pick);
    let file = gio::SimpleAction::new("own", None);
    let asked = Rc::clone(send);
    file.connect_activate(move |_, _| asked(Event::OpenWallpaper));
    actions.add_action(&file);

    let button = gtk::MenuButton::new();
    button.add_css_class("list-row");
    button.set_child(Some(&inside));
    button.set_menu_model(Some(&menu));
    button.insert_action_group("wallpaper", Some(&actions));
    button.set_widget_name(&focus_name("wallpaper"));
    name(&button, &row.label);
    button.set_sensitive(!page.read_only);
    button
}

/// The page under its header: the banner, then the three groups.
pub fn draw(page: &model::Appearance, tokens: &Tokens, send: &Send) -> gtk::Widget {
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
