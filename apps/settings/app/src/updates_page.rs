//! System Updates (`#1547`, `05-settings-updates-dark.png`): top-ruled copper reboot-ready hero
//! card, release highlights with monospace tags, `bootc A/B` deployments, machined segmented
//! preferences, and quiet background layer rows (Flatpak, VS Code, Firmware).

use std::rc::Rc;

use alder_settings_model::Event;
use alder_settings_model::updates::{
    Channel, DeploymentBadge, DeploymentRow, HeroCard, HighlightRow, LayerRow, LayerRowEnd,
    UpdatePolicy, Updates, UpdatesEvent,
};
use alder_tokens::Tokens;
use alder_ui::widgets;
use alder_view::{ActionId, Tone};
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;
use libadwaita::gtk::{gdk, gdk_pixbuf, gio, glib};

use crate::pages::{self as page, Send, focus_name, icon, text};
use crate::parts::{card, row, size, space, tile, words};

/// Alder's brand tile, rendered crisp at 2x for the reboot-ready hero card.
const MARK: &str = include_str!("../../../../design/assets/app-icons/store.svg");

fn brand_mark(side: i32) -> gtk::Image {
    let image = gtk::Image::new();
    image.set_pixel_size(side);
    image.set_valign(gtk::Align::Center);
    let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_static(MARK.as_bytes()));
    let twice = side.saturating_mul(2);
    match gdk_pixbuf::Pixbuf::from_stream_at_scale(
        &stream,
        twice,
        twice,
        true,
        gio::Cancellable::NONE,
    ) {
        Ok(pixels) => image.set_paintable(Some(&gdk::Texture::for_pixbuf(&pixels))),
        Err(error) => tracing::warn!(%error, "cannot draw Alder mark"),
    }
    image
}

fn section_head(column: &gtk::Box, title: &str, trailing: Option<&str>, first: bool) {
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    head.add_css_class("updates-section-head");
    if first {
        head.add_css_class("first");
    }
    let heading = text(&title.to_uppercase(), "updates-section-title");
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    heading.set_hexpand(true);
    head.append(&heading);
    if let Some(meta) = trailing {
        let right = text(meta, "updates-section-meta");
        right.set_xalign(1.0);
        head.append(&right);
    }
    column.append(&head);
}

fn hero_card(hero: &HeroCard, tokens: &Tokens, send: &Send) -> gtk::Box {
    let box_card = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "4"));
    box_card.add_css_class("alder-card");
    box_card.add_css_class("updates-hero");
    if hero.accent_top {
        box_card.add_css_class("accent-top");
    }

    if hero.brand_mark {
        box_card.append(&brand_mark(size(tokens, "mono-lg")));
    } else {
        let tone_class = match hero.tone {
            Tone::Ok => Some("ok"),
            Tone::Danger | Tone::Warn => Some("danger"),
            Tone::Accent => Some("busy"),
            Tone::Neutral | Tone::Info => None,
        };
        let badge = gtk::CenterBox::new();
        badge.add_css_class("glyph");
        badge.add_css_class("updates-hero-icon");
        if let Some(cls) = tone_class {
            badge.add_css_class(cls);
        }
        let side = size(tokens, "mono-lg");
        badge.set_size_request(side, side);
        badge.set_valign(gtk::Align::Center);
        badge.set_center_widget(Some(&icon(hero.icon.as_str())));
        box_card.append(&badge);
    }

    let copy = gtk::Box::new(gtk::Orientation::Vertical, space(tokens, "1") / 2);
    copy.set_hexpand(true);
    copy.set_valign(gtk::Align::Center);
    let title = text(hero.title.as_str(), "updates-hero-title");
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    copy.append(&title);
    let detail = text(hero.detail.as_str(), "hint");
    detail.set_wrap(true);
    copy.append(&detail);
    if let Some(note) = &hero.note {
        let note_label = text(note.as_str(), "updates-note");
        copy.append(&note_label);
    }
    box_card.append(&copy);

    if hero.secondary_action.is_some() || hero.primary_action.is_some() {
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "2"));
        actions.set_valign(gtk::Align::Center);
        let send = Rc::clone(send);
        let on_action: Rc<dyn Fn(&ActionId)> = Rc::new(move |id| match id.as_str() {
            "restart-now" | "restart-and-update" => {
                send(Event::Updates(UpdatesEvent::RestartAndUpdate));
            }
            "cancel-rollback" => send(Event::Updates(UpdatesEvent::CancelRollback)),
            "check-now" => send(Event::Updates(UpdatesEvent::CheckNow)),
            _ => {}
        });
        if let Some(action) = &hero.secondary_action {
            let btn = widgets::button(action, false, &on_action);
            btn.set_widget_name(&focus_name(action.id.as_str()));
            actions.append(&btn);
        }
        if let Some(action) = &hero.primary_action {
            let btn = widgets::button(action, false, &on_action);
            btn.set_widget_name(&focus_name(action.id.as_str()));
            actions.append(&btn);
        }
        box_card.append(&actions);
    }

    box_card
}

fn highlight_row(item: &HighlightRow, tokens: &Tokens) -> gtk::Box {
    let line = row(tokens, None);
    line.append(&tile(tokens, item.icon.as_str(), None));
    line.append(&words(item.title.as_str(), item.detail.as_str()));

    let tag = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tag.add_css_class("alder-tag");
    tag.add_css_class("updates-tag");
    tag.set_valign(gtk::Align::Center);
    let label = gtk::Label::new(Some(item.tag.as_str()));
    label.add_css_class("mono");
    tag.append(&label);
    line.append(&tag);
    line
}

fn deployment_row(dep: &DeploymentRow, tokens: &Tokens, send: &Send) -> gtk::Box {
    let line = row(tokens, None);

    let ver = text(dep.version.as_str(), "dep-ver");
    ver.add_css_class("mono");
    if dep.muted {
        ver.add_css_class("muted");
    }
    ver.set_valign(gtk::Align::Center);
    line.append(&ver);

    let copy = gtk::Box::new(gtk::Orientation::Vertical, 0);
    copy.set_valign(gtk::Align::Center);
    copy.set_hexpand(true);
    let title = text(
        dep.title.as_str(),
        if dep.muted {
            "dep-title-muted"
        } else {
            "row-title"
        },
    );
    copy.append(&title);
    let meta = text(dep.meta.as_str(), "dep-meta");
    meta.add_css_class("mono");
    copy.append(&meta);
    line.append(&copy);

    match &dep.badge {
        DeploymentBadge::Next(label) => {
            line.append(&widgets::status_pill(Tone::Accent, label));
        }
        DeploymentBadge::Running(label) => {
            line.append(&widgets::status_pill(Tone::Ok, label));
        }
        DeploymentBadge::Rollback(action) => {
            let send = Rc::clone(send);
            let on_action: Rc<dyn Fn(&ActionId)> = Rc::new(move |_| {
                send(Event::Updates(UpdatesEvent::RequestRollback));
            });
            let btn = widgets::button(action, true, &on_action);
            btn.set_widget_name(&focus_name("rollback"));
            line.append(&btn);
        }
        DeploymentBadge::Quiet(label) => {
            let note = text(label.as_str(), "note");
            note.set_valign(gtk::Align::Center);
            line.append(&note);
        }
    }

    line
}

fn segmented<T: Copy + Eq + 'static>(
    items: &[(T, &str, &str)],
    active: T,
    group_id: &str,
    on_pick: impl Fn(T) + 'static,
) -> gtk::Box {
    let on_pick = Rc::new(on_pick);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bar.add_css_class("alder-segmented");
    bar.set_valign(gtk::Align::Center);
    for (value, label, id) in items {
        let chosen = *value == active;
        let btn = gtk::Button::with_label(label);
        btn.set_has_frame(false);
        btn.set_widget_name(&focus_name(&format!("{group_id}-{id}")));
        if chosen {
            btn.add_css_class("on");
        }
        btn.update_state(&[gtk::accessible::State::Pressed(if chosen {
            gtk::AccessibleTristate::True
        } else {
            gtk::AccessibleTristate::False
        })]);
        let cb = Rc::clone(&on_pick);
        let picked = *value;
        btn.connect_clicked(move |_| cb(picked));
        bar.append(&btn);
    }
    bar
}

fn preferences_card(view: &Updates, tokens: &Tokens, send: &Send) -> gtk::Box {
    let list = card();

    // Release channel
    let ch_row = row(tokens, None);
    ch_row.append(&words("Release channel", view.preferences.channel.detail()));
    let send_ch = Rc::clone(send);
    let ch_items = [
        (
            Channel::Stable,
            Channel::Stable.label(),
            Channel::Stable.id(),
        ),
        (
            Channel::Testing,
            Channel::Testing.label(),
            Channel::Testing.id(),
        ),
    ];
    ch_row.append(&segmented(
        &ch_items,
        view.preferences.channel,
        "channel",
        move |channel| send_ch(Event::Updates(UpdatesEvent::SetChannel(channel))),
    ));
    list.append(&ch_row);

    // Background downloads / update policy
    let pol_row = row(tokens, None);
    pol_row.append(&words(
        "Background downloads",
        view.preferences.policy.detail(),
    ));
    let send_pol = Rc::clone(send);
    let pol_items = [
        (
            UpdatePolicy::Automatic,
            UpdatePolicy::Automatic.label(),
            UpdatePolicy::Automatic.id(),
        ),
        (
            UpdatePolicy::Notify,
            UpdatePolicy::Notify.label(),
            UpdatePolicy::Notify.id(),
        ),
        (
            UpdatePolicy::Manual,
            UpdatePolicy::Manual.label(),
            UpdatePolicy::Manual.id(),
        ),
    ];
    pol_row.append(&segmented(
        &pol_items,
        view.preferences.policy,
        "policy",
        move |policy| send_pol(Event::Updates(UpdatesEvent::SetPolicy(policy))),
    ));
    list.append(&pol_row);

    // Pause on metered connections
    let met_row = row(tokens, None);
    met_row.append(&words(
        "Pause on metered connections",
        "Wait until connected to unmetered Wi-Fi or wired Ethernet.",
    ));
    let switch = gtk::Switch::new();
    switch.set_active(view.preferences.pause_on_metered);
    switch.set_valign(gtk::Align::Center);
    switch.set_widget_name(&focus_name("pause-metered"));
    switch.update_property(&[gtk::accessible::Property::Label(
        "Pause on metered connections",
    )]);
    let send_met = Rc::clone(send);
    switch.connect_state_set(move |_, on| {
        send_met(Event::Updates(UpdatesEvent::SetPauseOnMetered(on)));
        gtk::glib::Propagation::Stop
    });
    met_row.append(&switch);
    list.append(&met_row);

    list
}

fn layer_row(layer: &LayerRow, tokens: &Tokens, send: &Send) -> gtk::Box {
    let line = row(tokens, None);
    line.append(&tile(tokens, layer.icon.as_str(), None));
    line.append(&words(layer.title.as_str(), layer.detail.as_str()));

    match &layer.end {
        LayerRowEnd::Quiet(status) => {
            let label = text(status.as_str(), "updates-layer-status");
            label.set_valign(gtk::Align::Center);
            label.set_xalign(1.0);
            line.append(&label);
        }
        LayerRowEnd::Action(action) => {
            let send = Rc::clone(send);
            let on_action: Rc<dyn Fn(&ActionId)> = Rc::new(move |_| {
                send(Event::Updates(UpdatesEvent::RequestFirmwareUpdate));
            });
            let btn = widgets::button(action, true, &on_action);
            btn.set_widget_name(&focus_name("update-firmware"));
            line.append(&btn);
        }
    }

    line
}

/// Builds the System Updates page under the header.
pub fn build(view: &Updates, tokens: &Tokens, send: &Send) -> gtk::Widget {
    let column = page::column(tokens);
    column.add_css_class("updates-page");

    column.append(&hero_card(&view.hero, tokens, send));

    if let Some(heading) = &view.highlights_heading
        && !view.highlights.is_empty()
    {
        section_head(&column, heading.as_str(), None, false);
        let list = card();
        for item in &view.highlights {
            list.append(&highlight_row(item, tokens));
        }
        column.append(&list);
    }

    if !view.deployments.is_empty() || view.deployments_empty_note.is_some() {
        section_head(
            &column,
            "Versions on this computer",
            Some("bootc A/B"),
            false,
        );
        let list = card();
        if !view.deployments.is_empty() {
            for dep in &view.deployments {
                list.append(&deployment_row(dep, tokens, send));
            }
        } else if let Some(note) = &view.deployments_empty_note {
            let line = row(tokens, Some("tight"));
            line.append(&words(note.as_str(), ""));
            list.append(&line);
        }
        column.append(&list);
    }

    section_head(&column, "Preferences", None, false);
    column.append(&preferences_card(view, tokens, send));

    if !view.layers.is_empty() {
        section_head(&column, "Apps & firmware", Some("Background layers"), false);
        let list = card();
        for layer in &view.layers {
            list.append(&layer_row(layer, tokens, send));
        }
        column.append(&list);
    }

    if let Some(notice) = &view.notice {
        let label = text(notice.as_str(), "hint");
        label.set_wrap(true);
        label.set_margin_top(space(tokens, "3"));
        column.append(&label);
    }

    page::scrolled(&column, tokens)
}
