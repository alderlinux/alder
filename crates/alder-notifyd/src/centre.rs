//! The notification centre: one panel above the clock as two stacked cards (`06-notifications.png`).
//! The first holds history grouped by app, newest first; the second the date and a month grid that
//! starts on Monday. The agenda is absent until a calendar source is decided (issue 236).
//!
//! The presenter keeps nothing it cannot rebuild from the model: `render` maps the history to
//! widgets, clicks go back through [`crate::dismiss`], [`crate::clear_all`] and friends. The panel
//! is exposed on the session bus as actions of `dev.alderlinux.Notifyd`: `toggle`, and the read-only
//! states `mode` ("hidden" or "open"), `count` (unread) and `dnd` for the clock in the taskbar.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use alder_apps::open::{Launch, Launcher};
use alder_domain::AppId;
use alder_shell_model::calendar::{self, Facts, Month, Spill};
use alder_shell_model::notify::{
    EARLIER_AFTER_SECS, Group, Notification, Notifications, Urgency, age_label, body_markup,
    group_by_app,
};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::toasts::icon;
use crate::{Shared, dismiss, emit_action, emit_reply, wall_secs};

pub struct Centre {
    window: gtk::Window,
    column: gtk::Box,
    mode: gio::SimpleAction,
    count: gio::SimpleAction,
    dnd: gio::SimpleAction,
    open: Cell<bool>,
    earlier_open: Cell<bool>,
    /// The month the calendar shows; reset to this month when the panel opens.
    month: Cell<Month>,
}

/// Today as a month and day, from the machine's clock.
fn today() -> (Month, u32) {
    glib::DateTime::now_local().map_or(
        (
            Month {
                year: 1970,
                month: 1,
            },
            1,
        ),
        |d| {
            (
                Month {
                    year: d.year(),
                    month: u32::try_from(d.month()).unwrap_or(1),
                },
                u32::try_from(d.day_of_month()).unwrap_or(1),
            )
        },
    )
}

/// Days in the month of a date: the day before the first of the next month.
fn month_length(d: &glib::DateTime) -> u32 {
    d.add_months(1)
        .and_then(|n| n.add_days(-1))
        .map_or(30, |last| u32::try_from(last.day_of_month()).unwrap_or(30))
}

/// The calendar facts of a month, from GLib's calendar.
fn facts(m: Month) -> Facts {
    let first =
        glib::DateTime::from_local(m.year, i32::try_from(m.month).unwrap_or(1), 1, 0, 0, 0.0).ok();
    Facts {
        // GLib counts the weekday from 1 (Monday) to 7 (Sunday).
        first_weekday: first.as_ref().map_or(0, |d| {
            u32::try_from(d.day_of_week().saturating_sub(1)).unwrap_or(0)
        }),
        days: first.as_ref().map_or(30, month_length),
        days_before: first
            .as_ref()
            .and_then(|d| d.add_months(-1).ok())
            .map_or(30, |d| month_length(&d)),
    }
}

fn open_notification_settings() {
    let launcher = alder_apps_gio::GioLauncher::new(alder_ui::activation_token);
    let page = Launch::Activate(AppId::new("kcm_notifications"));
    if let Err(e) = launcher.launch(&page) {
        tracing::warn!(error = %e, "could not open the notification settings");
    }
}

impl Centre {
    pub fn new(app: &gtk::Application, shared: &Shared) -> Rc<Centre> {
        let tokens = alder_tokens::Tokens::load().ok();
        let width = tokens.as_ref().map_or(392.0, |t| t.shell("panel-width")) as i32;
        let gap = tokens.as_ref().map_or(8.0, |t| t.shell("panel-gap")) as i32;
        let window = gtk::Window::new();
        window.set_application(Some(app));
        window.add_css_class("alder-surface");
        alder_ui::layer_surface(
            &window,
            "alder-notification-centre",
            Layer::Overlay,
            &[Edge::Top, Edge::Bottom, Edge::Left, Edge::Right],
        );
        let column = gtk::Box::new(gtk::Orientation::Vertical, gap);
        column.set_size_request(width, -1);
        column.set_halign(gtk::Align::End);
        column.set_valign(gtk::Align::End);
        column.set_margin_end(gap);
        column.set_margin_bottom(gap);
        column.set_vexpand(true);
        column.set_hexpand(true);
        let veil = gtk::Box::new(gtk::Orientation::Vertical, 0);
        veil.append(&column);
        window.set_child(Some(&veil));

        let c = Rc::new(Centre {
            window,
            column,
            mode: gio::SimpleAction::new_stateful(
                "mode",
                Some(glib::VariantTy::STRING),
                &"hidden".to_variant(),
            ),
            count: gio::SimpleAction::new_stateful("count", None, &0i32.to_variant()),
            dnd: gio::SimpleAction::new_stateful("dnd", None, &false.to_variant()),
            open: Cell::new(false),
            earlier_open: Cell::new(false),
            month: Cell::new(Month {
                year: 1970,
                month: 1,
            }),
        });
        // `mode` and `count` are read-only: they take no activation.
        c.mode.set_enabled(false);
        c.count.set_enabled(false);
        let s = shared.clone();
        c.dnd.connect_change_state(move |_, v| {
            if let Some(on) = v.and_then(|v| v.get::<bool>()) {
                s.borrow_mut().model.set_do_not_disturb(on);
                crate::refresh(&s);
            }
        });

        // A click on the veil (not on a card) closes the panel. The cards are not claimed by a
        // gesture of their own: a claiming parent would swallow its buttons' clicks.
        let outside = gtk::GestureClick::new();
        let (cc, sh, v) = (c.clone(), shared.clone(), veil.clone());
        outside.connect_released(move |_, _, x, y| {
            let hit = v.pick(x, y, gtk::PickFlags::DEFAULT);
            if hit.is_none_or(|w| w == v.clone().upcast::<gtk::Widget>()) {
                cc.set_open(false, &sh);
            }
        });
        veil.add_controller(outside);
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let (cc, sh) = (c.clone(), shared.clone());
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                cc.set_open(false, &sh);
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        c.window.add_controller(keys);
        c
    }

    pub fn actions(&self) -> [&gio::SimpleAction; 3] {
        [&self.mode, &self.count, &self.dnd]
    }

    pub fn toggle(self: &Rc<Self>, shared: &Shared) {
        self.set_open(!self.open.get(), shared);
    }

    fn set_open(self: &Rc<Self>, open: bool, shared: &Shared) {
        if self.open.get() == open {
            return;
        }
        self.open.set(open);
        self.mode
            .set_state(&(if open { "open" } else { "hidden" }).to_variant());
        if open {
            self.month.set(today().0);
            self.earlier_open.set(false);
            // Opening the centre reads everything in it.
            shared.borrow_mut().model.mark_all_read();
            crate::refresh(shared);
            self.window.set_keyboard_mode(KeyboardMode::Exclusive);
            self.window.present();
        } else {
            self.window.set_keyboard_mode(KeyboardMode::None);
            self.window.set_visible(false);
        }
    }

    /// Called after every change to the model: the states for the clock, and the cards if open.
    pub fn update(
        self: &Rc<Self>,
        model: &Notifications,
        times: &HashMap<u32, i64>,
        shared: &Shared,
    ) {
        let unread = i32::try_from(model.unread()).unwrap_or(i32::MAX);
        self.count.set_state(&unread.to_variant());
        self.dnd.set_state(&model.do_not_disturb().to_variant());
        if self.open.get() {
            self.render(model, times, shared);
        }
    }

    fn render(self: &Rc<Self>, model: &Notifications, times: &HashMap<u32, i64>, shared: &Shared) {
        while let Some(c) = self.column.first_child() {
            self.column.remove(&c);
        }
        self.column
            .append(&self.notifications_card(model, times, shared));
        self.column.append(&self.calendar_card());
    }

    fn notifications_card(
        self: &Rc<Self>,
        model: &Notifications,
        times: &HashMap<u32, i64>,
        shared: &Shared,
    ) -> gtk::Widget {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("nc-card");
        let now = wall_secs();
        let age = |n: &Notification| -> u64 {
            times
                .get(&n.id.get())
                .map_or(0, |t| u64::try_from(now - t).unwrap_or(0))
        };

        let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        head.add_css_class("nc-head");
        let title = gtk::Label::new(Some("Notifications"));
        title.add_css_class("nc-title");
        title.set_xalign(0.0);
        title.set_hexpand(true);
        head.append(&title);
        let dnd = gtk::ToggleButton::new();
        dnd.add_css_class("nc-pill");
        let dnd_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        dnd_row.append(&gtk::Image::from_icon_name(
            "notifications-disabled-symbolic",
        ));
        dnd_row.append(&gtk::Label::new(Some("Do not disturb")));
        dnd.set_child(Some(&dnd_row));
        dnd.set_active(model.do_not_disturb());
        let sh = shared.clone();
        dnd.connect_clicked(move |b| {
            sh.borrow_mut().model.set_do_not_disturb(b.is_active());
            crate::refresh(&sh);
        });
        head.append(&dnd);
        let history = model.history();
        let clear = gtk::Button::with_label("Clear all");
        clear.add_css_class("nc-pill");
        clear.set_sensitive(!history.is_empty());
        let sh = shared.clone();
        clear.connect_clicked(move |_| crate::clear_all(&sh));
        head.append(&clear);
        card.append(&head);

        let (recent, earlier): (Vec<&Notification>, Vec<&Notification>) = history
            .iter()
            .copied()
            .partition(|n| age(n) < EARLIER_AFTER_SECS);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 8);
        list.add_css_class("nc-list");
        if history.is_empty() {
            let empty = gtk::Label::new(Some(if model.do_not_disturb() {
                "Nothing new. Do not disturb is on."
            } else {
                "Nothing new"
            }));
            empty.add_css_class("nc-empty");
            list.append(&empty);
        }
        for g in group_by_app(&recent) {
            list.append(&group_card(&g, &age, shared));
        }
        if self.earlier_open.get() {
            for g in group_by_app(&earlier) {
                list.append(&group_card(&g, &age, shared));
            }
        }
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_max_content_height(520);
        scroll.set_child(Some(&list));
        card.append(&scroll);

        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        foot.add_css_class("nc-foot");
        if !earlier.is_empty() {
            let b = gtk::Button::new();
            b.add_css_class("nc-link");
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            row.append(&gtk::Image::from_icon_name("document-open-recent-symbolic"));
            row.append(&gtk::Label::new(Some(&format!(
                "Earlier \u{b7} {}",
                earlier.len()
            ))));
            b.set_child(Some(&row));
            let (c, sh) = (self.clone(), shared.clone());
            b.connect_clicked(move |_| {
                c.earlier_open.set(!c.earlier_open.get());
                crate::refresh(&sh);
            });
            foot.append(&b);
        }
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        foot.append(&spacer);
        let settings = gtk::Button::new();
        settings.add_css_class("nc-link");
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        row.append(&gtk::Image::from_icon_name(
            "preferences-system-notifications-symbolic",
        ));
        row.append(&gtk::Label::new(Some("Notification settings")));
        settings.set_child(Some(&row));
        settings.connect_clicked(|_| open_notification_settings());
        foot.append(&settings);
        card.append(&foot);
        card.upcast()
    }

    fn calendar_card(self: &Rc<Self>) -> gtk::Widget {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("nc-card");
        card.add_css_class("nc-cal");
        let (this_month, today_day) = today();
        let day = glib::DateTime::now_local()
            .ok()
            .and_then(|d| d.format("%A, %-e %B").ok())
            .map_or_else(String::new, |s| s.to_string());
        let heading = gtk::Label::new(Some(&day));
        heading.add_css_class("nc-day");
        heading.set_xalign(0.0);
        card.append(&heading);

        let shown = self.month.get();
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        bar.add_css_class("nc-month");
        let name = glib::DateTime::from_local(
            shown.year,
            i32::try_from(shown.month).unwrap_or(1),
            1,
            0,
            0,
            0.0,
        )
        .ok()
        .and_then(|d| d.format("%B %Y").ok())
        .map_or_else(String::new, |s| s.to_string());
        let label = gtk::Label::new(Some(&name));
        label.add_css_class("nc-monthname");
        label.set_xalign(0.0);
        label.set_hexpand(true);
        bar.append(&label);
        for (icon_name, delta) in [("go-up-symbolic", -1), ("go-down-symbolic", 1)] {
            let b = gtk::Button::from_icon_name(icon_name);
            b.add_css_class("nc-nav");
            b.set_tooltip_text(Some(if delta < 0 {
                "Previous month"
            } else {
                "Next month"
            }));
            let this = self.clone();
            b.connect_clicked(move |_| {
                let m = this.month.get();
                this.month
                    .set(if delta < 0 { m.previous() } else { m.next() });
                this.redraw_calendar();
            });
            bar.append(&b);
        }
        card.append(&bar);

        let grid = gtk::Grid::new();
        grid.add_css_class("nc-grid");
        grid.set_column_homogeneous(true);
        grid.set_row_homogeneous(true);
        for (i, d) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
            .iter()
            .enumerate()
        {
            let l = gtk::Label::new(Some(d));
            l.add_css_class("nc-dow");
            grid.attach(&l, i as i32, 0, 1, 1);
        }
        for (r, week) in calendar::month_grid(facts(shown)).iter().enumerate() {
            for (i, cell) in week.iter().enumerate() {
                let l = gtk::Label::new(Some(&cell.day.to_string()));
                l.add_css_class("nc-d");
                if cell.spill != Spill::In {
                    l.add_css_class("out");
                }
                if cell.spill == Spill::In && shown == this_month && cell.day == today_day {
                    l.add_css_class("today");
                }
                l.set_halign(gtk::Align::Center);
                let (col, row) = (i32::try_from(i).unwrap_or(0), i32::try_from(r).unwrap_or(0));
                grid.attach(&l, col, row.saturating_add(1), 1, 1);
            }
        }
        card.append(&grid);
        card.upcast()
    }

    /// Replace only the calendar card (changing month must not rebuild the notifications).
    fn redraw_calendar(self: &Rc<Self>) {
        if let Some(last) = self.column.last_child() {
            self.column.remove(&last);
        }
        self.column.append(&self.calendar_card());
    }
}

fn group_card(g: &Group<'_>, age: &impl Fn(&Notification) -> u64, shared: &Shared) -> gtk::Widget {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("nc-group");
    let Some(first) = g.items.first() else {
        return card.upcast();
    };
    // One quiet line for a lone low-priority notice.
    if g.items.len() == 1 && first.urgency == Urgency::Low {
        card.append(&quiet_row(first, age(first), shared));
        return card.upcast();
    }
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    head.add_css_class("nc-ghead");
    head.append(&icon(first, 18));
    let name = if g.items.len() > 1 {
        format!("{} \u{b7} {}", g.app_name, g.items.len())
    } else {
        g.app_name.to_owned()
    };
    let l = gtk::Label::new(Some(&name));
    l.add_css_class("nc-app");
    l.set_xalign(0.0);
    l.set_hexpand(true);
    head.append(&l);
    let when = gtk::Label::new(Some(&age_label(age(first))));
    when.add_css_class("nc-age");
    head.append(&when);
    card.append(&head);
    for n in &g.items {
        card.append(&item(n, shared));
    }
    card.upcast()
}

fn quiet_row(n: &Notification, age: u64, shared: &Shared) -> gtk::Widget {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.add_css_class("nc-quiet");
    row.append(&icon(n, 18));
    let t = gtk::Label::new(Some(&n.summary));
    t.add_css_class("nc-qtitle");
    t.set_ellipsize(gtk::pango::EllipsizeMode::End);
    row.append(&t);
    let b = gtk::Label::new(Some(&n.body.lines().next().unwrap_or("").to_owned()));
    b.add_css_class("nc-qbody");
    b.set_ellipsize(gtk::pango::EllipsizeMode::End);
    b.set_hexpand(true);
    b.set_xalign(0.0);
    row.append(&b);
    let a = gtk::Label::new(Some(&age_label(age)));
    a.add_css_class("nc-age");
    row.append(&a);
    row.append(&dismiss_button(n, shared));
    row.upcast()
}

fn dismiss_button(n: &Notification, shared: &Shared) -> gtk::Button {
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.add_css_class("nc-x");
    close.set_valign(gtk::Align::Start);
    close.set_tooltip_text(Some("Dismiss"));
    let (id, sh) = (n.id, shared.clone());
    close.connect_clicked(move |_| dismiss(&sh, id));
    close
}

fn item(n: &Notification, shared: &Shared) -> gtk::Widget {
    let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
    col.add_css_class("nc-item");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = gtk::Label::new(Some(&n.summary));
    title.add_css_class("nc-ititle");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    head.append(&title);
    head.append(&dismiss_button(n, shared));
    col.append(&head);
    if !n.body.is_empty() {
        let body = gtk::Label::new(None);
        body.set_markup(&body_markup(&n.body));
        body.add_css_class("nc-ibody");
        body.set_xalign(0.0);
        body.set_wrap(true);
        body.set_lines(3);
        body.set_ellipsize(gtk::pango::EllipsizeMode::End);
        col.append(&body);
    }
    let buttons: Vec<_> = n
        .actions
        .iter()
        .filter(|(k, _)| k != "default" && k != "inline-reply")
        .take(3)
        .collect();
    if !buttons.is_empty() {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.set_margin_top(6);
        for (i, (key, label)) in buttons.iter().enumerate() {
            let b = gtk::Button::with_label(label);
            b.add_css_class("nc-action");
            if i == 0 {
                b.add_css_class("primary");
            }
            let (id, key, sh) = (n.id, key.clone(), shared.clone());
            b.connect_clicked(move |_| {
                emit_action(&sh.borrow(), id, &key);
                dismiss(&sh, id);
            });
            row.append(&b);
        }
        col.append(&row);
    }
    if n.actions.iter().any(|(k, _)| k == "inline-reply") {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.set_margin_top(6);
        let entry = gtk::Entry::new();
        entry.add_css_class("nc-reply");
        entry.set_placeholder_text(Some("Reply\u{2026}"));
        entry.set_hexpand(true);
        let send = gtk::Button::from_icon_name("mail-send-symbolic");
        send.add_css_class("nc-send");
        send.set_tooltip_text(Some("Send"));
        let go = {
            let (id, sh, entry) = (n.id, shared.clone(), entry.clone());
            move || {
                let text = entry.text().to_string();
                if !text.is_empty() {
                    emit_reply(&sh.borrow(), id, &text);
                    dismiss(&sh, id);
                }
            }
        };
        let g2 = go.clone();
        entry.connect_activate(move |_| g2());
        send.connect_clicked(move |_| go());
        row.append(&entry);
        row.append(&send);
        col.append(&row);
    }
    // A click on the body opens the notification: its default action, then it is done.
    if n.actions.iter().any(|(k, _)| k == "default") {
        let click = gtk::GestureClick::new();
        let (id, sh) = (n.id, shared.clone());
        click.connect_released(move |_, _, _, _| {
            emit_action(&sh.borrow(), id, "default");
            dismiss(&sh, id);
        });
        title.add_controller(click);
    }
    col.upcast()
}
