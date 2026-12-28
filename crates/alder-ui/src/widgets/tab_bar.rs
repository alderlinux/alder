//! Unified scrollable, accessible tab strip widget shared by Files, Editor, and Terminal (#1532).

use std::rc::Rc;

use alder_view::{ActionId, IconName, Label, Lead, Tab, Tone};
use gtk4 as gtk;
use gtk4::glib;
use gtk4::pango;
use gtk4::prelude::*;

use super::{MonogramSize, app_icon, icon, metric, monogram, name};

/// Callbacks for [`tab_bar`].
pub struct TabBarCallbacks {
    /// Fired when a tab is clicked/selected.
    pub on_select: Rc<dyn Fn(&ActionId)>,
    /// Fired when a tab's close button is clicked.
    pub on_close: Rc<dyn Fn(&ActionId)>,
    /// Optional `+` button at the trailing edge of the strip (`(accessible label, callback)`).
    pub on_new: Option<(Label, Rc<dyn Fn()>)>,
}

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

/// Builds a scrollable, accessible tab strip from [`Tab`] values.
///
/// The active tab automatically scrolls into view once GTK finishes laying out the strip.
/// Set `homogeneous = true` for equal-width browser tabs (Files) or `false` for compact
/// content-sized tabs (Terminal, Editor).
pub fn tab_bar(
    tabs: &[Tab],
    list_label: &Label,
    homogeneous: bool,
    callbacks: TabBarCallbacks,
) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("alder-tabs");
    row.set_hexpand(true);

    let strip = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .homogeneous(homogeneous)
        .accessible_role(gtk::AccessibleRole::TabList)
        .build();
    name(&strip, list_label);

    let scroll = gtk::ScrolledWindow::builder()
        .child(&strip)
        .hexpand(true)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .build();
    row.append(&scroll);

    for (index, tab) in tabs.iter().enumerate() {
        let group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        group.add_css_class("alder-tab");
        if tab.current {
            group.add_css_class("current");
            let adjustment = scroll.hadjustment();
            group.add_tick_callback(move |group, _| {
                let Some(bounds) = group.parent().and_then(|p| group.compute_bounds(&p)) else {
                    return glib::ControlFlow::Break;
                };
                if bounds.width() == 0.0 {
                    return glib::ControlFlow::Continue;
                }
                adjustment.clamp_page(
                    f64::from(bounds.x()),
                    f64::from(bounds.x() + bounds.width()),
                );
                glib::ControlFlow::Break
            });
        }
        if !tab.current
            && index
                .checked_sub(1)
                .and_then(|i| tabs.get(i))
                .is_some_and(|prev| !prev.current)
        {
            let divider = gtk::Separator::new(gtk::Orientation::Vertical);
            divider.add_css_class("alder-tab-divider");
            group.append(&divider);
        }

        let focus = gtk::Button::builder()
            .has_frame(false)
            .hexpand(homogeneous)
            .accessible_role(gtk::AccessibleRole::Tab)
            .build();
        focus.add_css_class("alder-tab-focus");
        name(&focus, &tab.label);
        focus.update_state(&[gtk::accessible::State::Selected(Some(tab.current))]);
        if let Some(tip) = &tab.tooltip {
            focus.set_tooltip_text(Some(tip.as_str()));
        }

        let content = gtk::Box::new(gtk::Orientation::Horizontal, metric("row-icon-gap"));
        content.set_halign(if homogeneous {
            gtk::Align::Center
        } else {
            gtk::Align::Start
        });
        match &tab.lead {
            Lead::Icon(glyph) => content.append(&icon(glyph)),
            Lead::App(app) => content.append(&app_icon(app)),
            Lead::Grove(letter, dye) => {
                content.append(&monogram(*letter, *dye, MonogramSize::Chip))
            }
            Lead::None => (),
        }
        let title = gtk::Label::new(Some(tab.title.as_str()));
        title.set_ellipsize(pango::EllipsizeMode::Middle);
        title.set_single_line_mode(true);
        title.add_css_class("alder-tab-title");
        content.append(&title);
        if let Some(tone) = tab.indicator {
            let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            dot.add_css_class("alder-tab-dot");
            dot.add_css_class(tone_class(tone));
            dot.set_valign(gtk::Align::Center);
            content.append(&dot);
        }
        focus.set_child(Some(&content));

        let id = tab.id.clone();
        let on_select = Rc::clone(&callbacks.on_select);
        focus.connect_clicked(move |_| on_select(&id));
        group.append(&focus);

        if let Some(close_label) = &tab.close_label
            && let Ok(glyph) = IconName::new("x")
        {
            let close = gtk::Button::new();
            close.set_has_frame(false);
            close.add_css_class("alder-tab-close");
            close.set_valign(gtk::Align::Center);
            let image = icon(&glyph);
            image.set_pixel_size(metric("icon-sm"));
            close.set_child(Some(&image));
            name(&close, close_label);
            close.set_tooltip_text(Some(close_label.as_str()));
            let id = tab.id.clone();
            let on_close = Rc::clone(&callbacks.on_close);
            close.connect_clicked(move |_| on_close(&id));
            group.append(&close);
        }

        strip.append(&group);
    }

    if let Some((add_label, on_new)) = callbacks.on_new
        && let Ok(glyph) = IconName::new("plus")
    {
        let add = gtk::Button::new();
        add.set_has_frame(false);
        add.add_css_class("alder-tool");
        add.set_valign(gtk::Align::Center);
        add.set_child(Some(&icon(&glyph)));
        name(&add, &add_label);
        add.set_tooltip_text(Some(add_label.as_str()));
        add.connect_clicked(move |_| on_new());
        row.append(&add);
    }

    row
}
