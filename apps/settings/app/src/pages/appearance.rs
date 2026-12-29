//! The Appearance page as widgets: a function of the model's view. It keeps nothing.

use std::rc::Rc;

use alder_settings_model::{self as model, Appearance, Change, Event, Wallpaper, WallpaperChooser};
use alder_tokens::Tokens;
use alder_ui::widgets;
use alder_view::ActionId;
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;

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

fn surfaces(page: &Appearance, tokens: &Tokens, send: &Send) -> gtk::Box {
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
    card.append(&wallpaper(page, tokens, send));
    card
}

/// Stable widget-name suffix for a Fen wallpaper tile.
fn choice(wallpaper: &Wallpaper) -> &'static str {
    match wallpaper {
        Wallpaper::Automatic => "automatic",
        Wallpaper::Dawn => "dawn",
        Wallpaper::Dusk => "dusk",
        Wallpaper::Night => "night",
        Wallpaper::File(_) => "own",
    }
}

/// The wallpaper row on Appearance: opens the visual Wallpaper chooser dialog (`13w`, `13x`).
fn wallpaper(page: &Appearance, tokens: &Tokens, send: &Send) -> gtk::Button {
    let row = &page.wallpaper;
    let end = gtk::Box::new(
        gtk::Orientation::Horizontal,
        tokens.space("2").map_or(8, |v| v.round() as i32),
    );
    end.append(&text(row.value.as_str(), "value"));
    end.append(&icon("chevron-right"));
    let inside = line(row.title.as_str(), None, &end);
    inside.remove_css_class("list-row");

    let button = gtk::Button::new();
    button.add_css_class("list-row");
    button.add_css_class("wallpaper-row");
    button.set_child(Some(&inside));
    button.set_widget_name(&focus_name("wallpaper"));
    name(&button, &row.label);
    button.set_sensitive(!page.read_only);
    let asked = Rc::clone(send);
    button.connect_clicked(move |_| asked(Event::OpenWallpaperChooser));
    button
}

/// One selectable thumbnail tile inside the Wallpaper chooser (`13w`, `13x`).
fn wallpaper_tile(picture: gtk::Widget, title: &str, chosen: bool, tokens: &Tokens) -> gtk::Button {
    let button = gtk::Button::builder()
        .accessible_role(gtk::AccessibleRole::Radio)
        .build();
    button.add_css_class("pick");
    if chosen {
        button.add_css_class("on");
    }
    button.update_state(&[gtk::accessible::State::Checked(if chosen {
        gtk::AccessibleTristate::True
    } else {
        gtk::AccessibleTristate::False
    })]);
    let inside = gtk::Box::new(gtk::Orientation::Vertical, 0);
    inside.append(&picture);
    let caption = gtk::Box::new(
        gtk::Orientation::Horizontal,
        tokens.space("2").map_or(8, |v| v.round() as i32),
    );
    caption.add_css_class("caption");
    let radio = gtk::CenterBox::new();
    radio.add_css_class("radio");
    radio.set_valign(gtk::Align::Center);
    if chosen {
        radio.add_css_class("on");
        radio.set_center_widget(Some(&check(tokens)));
    }
    caption.append(&radio);
    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label.set_hexpand(true);
    caption.append(&label);
    inside.append(&caption);
    button.set_child(Some(&inside));
    button
}

fn dialog_heading(title: &str, first: bool) -> gtk::Label {
    let heading = text(title, "wp-group-title");
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    if first {
        heading.add_css_class("first");
    }
    heading
}

/// The visual Wallpaper chooser dialog (`13w`, `13x`), mounted inside an `adw::Dialog`.
pub fn wallpaper_dialog(
    page: &model::Appearance,
    chooser: &WallpaperChooser,
    tokens: &Tokens,
    send: &Send,
) -> gtk::Widget {
    let gap = tokens.space("3").map_or(12, |v| v.round() as i32);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.add_css_class("settings");
    root.add_css_class("wallpaper-dialog");

    // Header: centered title + close button.
    let head = gtk::CenterBox::new();
    head.add_css_class("wp-head");
    let title = gtk::Label::new(Some(chooser.title.as_str()));
    title.add_css_class("wp-title");
    head.set_center_widget(Some(&title));
    let close = gtk::Button::new();
    close.set_has_frame(false);
    close.add_css_class("alder-tool");
    close.set_valign(gtk::Align::Center);
    close.set_child(Some(&icon("x")));
    close.update_property(&[gtk::accessible::Property::Label("Close")]);
    let asked = Rc::clone(send);
    close.connect_clicked(move |_| asked(Event::CloseWallpaperChooser));
    head.set_end_widget(Some(&close));
    root.append(&head);

    // Body: Fen group (4 tiles), then Your picture group (optional own tile + Choose a picture...).
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.add_css_class("wp-body");
    body.append(&dialog_heading(chooser.fen_heading.as_str(), true));

    let fen_grid = gtk::Grid::new();
    fen_grid.set_column_homogeneous(true);
    fen_grid.set_column_spacing(u32::try_from(gap).unwrap_or(0));
    fen_grid.set_row_spacing(u32::try_from(gap).unwrap_or(0));
    for (index, item) in page.wallpaper.items.iter().enumerate() {
        let tile = wallpaper_tile(
            preview::wallpaper(tokens, item.preview),
            item.title.as_str(),
            item.chosen,
            tokens,
        );
        tile.set_widget_name(&focus_name(&format!("wp-{}", choice(&item.wallpaper))));
        name(&tile, &item.label);
        tile.set_sensitive(!page.read_only);
        let (asked, picked) = (Rc::clone(send), item.wallpaper.clone());
        tile.connect_clicked(move |_| asked(Event::Choose(Change::Wallpaper(picked.clone()))));
        fen_grid.attach(&tile, i32::try_from(index).unwrap_or(0), 0, 1, 1);
    }
    body.append(&fen_grid);

    body.append(&dialog_heading(chooser.own_heading.as_str(), false));
    let own_grid = gtk::Grid::new();
    own_grid.set_column_homogeneous(true);
    own_grid.set_column_spacing(u32::try_from(gap).unwrap_or(0));
    let dark = gtk::Settings::default().is_some_and(|s| s.is_gtk_application_prefer_dark_theme());
    let mut col = 0i32;
    if let Some(own) = &chooser.own {
        let tile = wallpaper_tile(
            preview::own_wallpaper(tokens, &own.path, dark),
            own.name.as_str(),
            own.chosen,
            tokens,
        );
        tile.set_widget_name(&focus_name("wp-own"));
        name(&tile, &own.label);
        tile.set_tooltip_text(Some(&own.path));
        tile.set_sensitive(!page.read_only);
        let (asked, path) = (Rc::clone(send), own.path.clone());
        tile.connect_clicked(move |_| {
            asked(Event::Choose(Change::Wallpaper(Wallpaper::File(
                path.clone(),
            ))))
        });
        own_grid.attach(&tile, col, 0, 1, 1);
        col += 1;
    }

    let add = gtk::Button::new();
    add.add_css_class("pick");
    add.add_css_class("wp-add");
    add.set_widget_name(&focus_name("wp-add"));
    add.update_property(&[gtk::accessible::Property::Label(chooser.choose.as_str())]);
    add.set_sensitive(!page.read_only);
    let add_inside = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let add_preview = gtk::CenterBox::new();
    add_preview.add_css_class("wp-add-preview");
    add_preview.set_size_request(-1, preview::wallpaper_height(tokens));
    let plus = icon("plus");
    if let Some(image) = plus.downcast_ref::<gtk::Image>() {
        image.set_pixel_size(tokens.app("file-glyph").map_or(22, |v| v.round() as i32));
    }
    add_preview.set_center_widget(Some(&plus));
    add_inside.append(&add_preview);
    let add_caption = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    add_caption.add_css_class("caption");
    add_caption.set_halign(gtk::Align::Center);
    add_caption.append(&gtk::Label::new(Some(chooser.choose.as_str())));
    add_inside.append(&add_caption);
    add.set_child(Some(&add_inside));
    let asked = Rc::clone(send);
    add.connect_clicked(move |_| asked(Event::OpenWallpaper));
    own_grid.attach(&add, col, 0, 1, 1);
    col += 1;

    // Keep the 4-column grid aligned with Fen's 4 tiles above.
    while col < 4 {
        let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        spacer.set_can_target(false);
        own_grid.attach(&spacer, col, 0, 1, 1);
        col += 1;
    }
    body.append(&own_grid);
    root.append(&body);

    // Footer: quiet note when own picture is in force + Done button.
    let foot = gtk::Box::new(
        gtk::Orientation::Horizontal,
        tokens.app("dlg-act-gap").map_or(8, |v| v.round() as i32),
    );
    foot.add_css_class("wp-foot");
    if let Some(note) = &chooser.note {
        let note_label = text(note.as_str(), "note");
        note_label.set_hexpand(true);
        note_label.set_valign(gtk::Align::Center);
        foot.append(&note_label);
    } else {
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        foot.append(&spacer);
    }
    let done = gtk::Button::with_label(chooser.done.as_str());
    done.add_css_class("wp-done");
    done.set_widget_name(&focus_name("wp-done"));
    let asked = Rc::clone(send);
    done.connect_clicked(move |_| asked(Event::CloseWallpaperChooser));
    foot.append(&done);
    root.append(&foot);

    root.upcast()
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
    column.append(&surfaces(page, tokens, send));
    whole.append(&scrolled(&column, tokens));
    whole.upcast()
}
