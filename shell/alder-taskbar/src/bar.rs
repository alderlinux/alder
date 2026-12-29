//! The bar's widgets. `refresh` maps the model's views to widgets; clicks go back through the
//! model's `click()`. The widgets keep no state of their own.

use alder_shell_model::quick::{Volume, Wifi, status_icons};
use alder_shell_model::{AppId, ClickAction, PagerEntry, TaskbarItem, pager};
use alder_ui::widgets::MonogramSize;
use alder_view::{IconName, Monogram};
use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::{Shared, grove_pill, jumplist, launch, previews, tray};

/// The Alder mark, symbolic so the bar's tokens colour it. Named by path, not through the icon theme,
/// so another icon theme does not take the brand off the bar.
const MARK: &str = "/usr/share/icons/Alder/symbolic/apps/alder-mark-symbolic.svg";
const LAUNCHER: &str = "dev.alderlinux.Launcher";
const LAUNCHER_PATH: &str = "/dev/alderlinux/Launcher";
const NOTIFYD: &str = "dev.alderlinux.Notifyd";
const NOTIFYD_PATH: &str = "/dev/alderlinux/Notifyd";
const QUICK_SETTINGS: &str = "dev.alderlinux.QuickSettings";
const QUICK_SETTINGS_PATH: &str = "/dev/alderlinux/QuickSettings";

/// The sizes `03-taskbar.png` draws the bar's own glyphs at, in logical pixels.
const GRID_GLYPH: i32 = 18;
const CHEVRON_GLYPH: i32 = 15;
const MOON_GLYPH: i32 = 15;
const STATUS_GLYPH: i32 = 16;
/// The battery is wider than it is tall, so it is drawn a step larger than its neighbours.
const BATTERY_GLYPH: i32 = 18;

/// A glyph of Alder's own icon set (`design/icons.toml`) at `size` px.
pub(crate) fn glyph(name: &str, size: i32) -> gtk::Image {
    // Every name here is a literal; a misspelt one draws nothing, which a screenshot shows.
    let image =
        IconName::new(name).map_or_else(|_| gtk::Image::new(), |n| alder_ui::widgets::icon(&n));
    image.set_pixel_size(size);
    image
}

pub struct Bar {
    window: gtk::Window,
    pager: gtk::Box,
    grove_sep: gtk::Box,
    grove_pill: gtk::Button,
    grid: gtk::Button,
    tasks: gtk::Box,
    time: gtk::Label,
    date: gtk::Label,
    /// What is on screen now: the shell redraws only when the views change.
    shown: std::cell::RefCell<(Vec<TaskbarItem>, Vec<PagerEntry>)>,
    /// The active grove pill last drawn beside the pager.
    shown_grove: std::cell::RefCell<Option<grove_pill::ActiveGrove>>,
    /// The progress and counts the icons were last drawn with.
    shown_progress: std::cell::RefCell<alder_shell_model::progress::Entries>,
    /// Whether the pager was last drawn with names.
    shown_names: std::cell::Cell<bool>,
    /// The status group's percentage beside the battery, and how to draw the group again.
    battery_percent: Rc<std::cell::Cell<bool>>,
    draw_status: Rc<dyn Fn()>,
    /// Event-driven `pactl subscribe` child keeping the volume/mute icon in sync (#1475).
    _sound_sub: Option<alder_system::sound::Running>,
}

impl Bar {
    pub fn new(app: &gtk::Application, shared: &Shared) -> Self {
        let tokens = alder_tokens::Tokens::load().ok();
        let height = tokens
            .as_ref()
            .map(|t| t.shell("bar-height"))
            .unwrap_or(52.0) as i32;
        let window = gtk::Window::new();
        window.set_application(Some(app));
        window.add_css_class("alder-bar");
        alder_ui::layer_surface(
            &window,
            "alder-taskbar",
            Layer::Top,
            &[Edge::Left, Edge::Right, Edge::Bottom],
        );
        window.auto_exclusive_zone_enable();
        window.set_default_size(-1, height);
        window.set_height_request(height);

        let left = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        left.add_css_class("tb-left");
        left.set_valign(gtk::Align::Center);
        let mark = gtk::Button::new();
        mark.add_css_class("tb-btn");
        mark.add_css_class("tb-mark");
        let logo = gtk::Image::from_gicon(&gio::FileIcon::new(&gio::File::for_path(MARK)));
        logo.set_pixel_size(22);
        mark.set_child(Some(&logo));
        left.append(&mark);
        let grid = gtk::Button::new();
        grid.add_css_class("tb-btn");
        grid.add_css_class("tb-grid");
        grid.set_child(Some(&glyph("layout-grid", GRID_GLYPH)));
        grid.set_tooltip_text(Some("All apps"));
        left.append(&grid);
        wire_launcher(&mark, &grid);
        let grid_for_bar = grid.clone();
        let pager = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        pager.add_css_class("pager");
        pager.set_valign(gtk::Align::Center);
        left.append(&pager);
        let grove_sep = gtk::Box::new(gtk::Orientation::Vertical, 0);
        grove_sep.add_css_class("tb-sep");
        grove_sep.set_valign(gtk::Align::Center);
        grove_sep.set_visible(false);
        let grove_pill = gtk::Button::new();
        grove_pill.add_css_class("grove-pill");
        grove_pill.set_valign(gtk::Align::Center);
        grove_pill.set_visible(false);
        grove_pill.connect_clicked(|_| launch::launch(&AppId::new("dev.alderlinux.Groves")));
        left.append(&grove_sep);
        left.append(&grove_pill);

        let tasks = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        tasks.add_css_class("tb-center");

        let clock = gtk::Box::new(gtk::Orientation::Vertical, 0);
        clock.add_css_class("clock");
        clock.set_valign(gtk::Align::Center);
        let time = gtk::Label::new(None);
        time.add_css_class("t");
        time.set_xalign(1.0);
        let date = gtk::Label::new(None);
        date.add_css_class("d");
        date.set_xalign(1.0);
        clock.append(&time);
        clock.append(&date);

        let status = gtk::Button::new();
        status.add_css_class("tb-btn");
        status.add_css_class("status");
        status.set_valign(gtk::Align::Center);
        let status_icons = gtk::Box::new(gtk::Orientation::Horizontal, 11);
        status.set_child(Some(&status_icons));
        let battery_percent = Rc::new(std::cell::Cell::new(shared.borrow().battery_percent));
        let (draw_status, sound_sub) = wire_status(&status, &status_icons, &battery_percent);
        let right = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        right.set_valign(gtk::Align::Center);
        // The clock is the button that opens the notification centre; the unread count or the
        // do-not-disturb moon sits beside it and nowhere else.
        let clock_btn = gtk::Button::new();
        clock_btn.add_css_class("tb-btn");
        clock_btn.add_css_class("clock-btn");
        clock_btn.set_valign(gtk::Align::Center);
        let clock_row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let count = gtk::Label::new(None);
        count.add_css_class("count");
        count.set_valign(gtk::Align::Center);
        count.set_visible(false);
        let moon = glyph("moon", MOON_GLYPH);
        moon.add_css_class("moon");
        moon.set_visible(false);
        clock_row.append(&count);
        clock_row.append(&moon);
        clock_row.append(&clock);
        clock_btn.set_child(Some(&clock_row));
        clock_btn.set_tooltip_text(Some("Notifications and calendar"));
        wire_notifications(&clock_btn, &count, &moon);
        // The tray chevron: absent until an app has a visible status-notifier item.
        let chevron = gtk::Button::new();
        chevron.add_css_class("tb-btn");
        chevron.add_css_class("tray-chevron");
        chevron.set_valign(gtk::Align::Center);
        chevron.set_child(Some(&glyph("chevron-up", CHEVRON_GLYPH)));
        chevron.set_tooltip_text(Some("Tray"));
        tray::wire(&chevron);
        right.append(&chevron);
        right.append(&status);
        right.append(&clock_btn);

        let layout = gtk::CenterBox::new();
        layout.add_css_class("tb");
        layout.set_start_widget(Some(&left));
        layout.set_center_widget(Some(&tasks));
        layout.set_end_widget(Some(&right));
        window.set_child(Some(&layout));

        let bar = Self {
            battery_percent,
            draw_status,
            _sound_sub: sound_sub,
            window,
            pager,
            grove_sep,
            grove_pill,
            grid: grid_for_bar,
            tasks,
            time,
            date,
            shown: Default::default(),
            shown_grove: Default::default(),
            shown_progress: Default::default(),
            shown_names: Default::default(),
        };
        bar.tick();
        let (t, d) = (bar.time.clone(), bar.date.clone());
        // The minute changes once a minute: wake on the minute, not on a poll.
        schedule_clock(t, d);
        bar
    }

    pub fn present(&self) {
        self.window.present();
    }

    fn tick(&self) {
        set_clock(&self.time, &self.date);
    }
}

fn set_clock(time: &gtk::Label, date: &gtk::Label) {
    if let Ok(now) = glib::DateTime::now_local() {
        if let Ok(s) = now.format("%H:%M") {
            time.set_text(&s);
        }
        if let Ok(s) = now.format("%a %-e %b") {
            date.set_text(&s);
        }
    }
}

fn schedule_clock(time: gtk::Label, date: gtk::Label) {
    let secs = glib::DateTime::now_local()
        .map(|n| 60 - n.second() as u32)
        .unwrap_or(60)
        .max(1);
    glib::timeout_add_seconds_local_once(secs, move || {
        set_clock(&time, &date);
        schedule_clock(time, date);
    });
}

/// The size of an app's icon on its tile (`shell.bar-icon`).
fn bar_icon() -> i32 {
    alder_tokens::Tokens::load().map_or(32, |t| t.shell("bar-icon") as i32)
}

/// The app's icon at `size` px, for the taskbar and the preview cards.
pub(crate) fn app_icon(item: &TaskbarItem, size: i32) -> gtk::Image {
    // The app's desktop file knows the best icon; the window's own icon name is the fallback.
    let from_desktop =
        launch::desktop_info(&item.app).and_then(|d| gio::prelude::AppInfoExt::icon(&d));
    let img = match (from_desktop, &item.icon) {
        (Some(i), _) => gtk::Image::from_gicon(&i),
        (None, Some(name)) => gtk::Image::from_icon_name(name),
        (None, None) => gtk::Image::from_icon_name(&item.app.as_str().to_lowercase()),
    };
    img.set_pixel_size(size);
    img.add_css_class("app-icon");
    img
}

fn task_button(
    item: &TaskbarItem,
    entry: Option<&alder_shell_model::progress::Entry>,
    shared: &Shared,
) -> gtk::Button {
    let overlay = gtk::Overlay::new();
    let img = app_icon(item, bar_icon());
    // The icon sits 3 px above centre (design: margin-top -3) to leave room for the marks.
    img.set_margin_bottom(6);
    img.set_halign(gtk::Align::Center);
    img.set_valign(gtk::Align::Center);
    overlay.set_child(Some(&img));

    let marks = gtk::Box::new(gtk::Orientation::Horizontal, 3);
    marks.add_css_class("ind");
    marks.set_halign(gtk::Align::Center);
    marks.set_valign(gtk::Align::End);
    marks.set_margin_bottom(3);
    for n in 0..item.running_marks() {
        let m = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        m.add_css_class("mark");
        if item.running_marks() == 1 {
            m.add_css_class("only");
        }
        if n == 0 && item.focused.is_some() {
            m.add_css_class("wide");
        }
        marks.append(&m);
    }
    // An app that reports progress gets a thin bar in place of its marks.
    if let Some(fraction) = entry.and_then(|e| e.progress) {
        let bar = gtk::ProgressBar::new();
        bar.add_css_class("tb-progress");
        bar.set_fraction(fraction);
        bar.set_hexpand(false);
        bar.set_width_request(24);
        bar.set_halign(gtk::Align::Center);
        bar.set_valign(gtk::Align::End);
        bar.set_margin_bottom(3);
        overlay.add_overlay(&bar);
    } else {
        overlay.add_overlay(&marks);
    }
    if let Some(n) = entry.and_then(|e| e.count) {
        let badge = gtk::Label::new(Some(&n.to_string()));
        badge.add_css_class("tb-count");
        badge.set_halign(gtk::Align::End);
        badge.set_valign(gtk::Align::Start);
        overlay.add_overlay(&badge);
    }

    let b = gtk::Button::new();
    b.set_child(Some(&overlay));
    b.add_css_class("task");
    // The tile is square (`shell.bar-item`), not as tall as the bar.
    b.set_valign(gtk::Align::Center);
    if item.focused.is_some() {
        b.add_css_class("focus");
    }
    if item.attention || entry.is_some_and(|e| e.urgent) {
        b.add_css_class("attn");
    }

    b.set_widget_name(item.app.as_str());
    if !item.windows.is_empty() {
        let motion = gtk::EventControllerMotion::new();
        let (s, app, btn) = (shared.clone(), item.app.clone(), b.clone());
        motion.connect_enter(move |_, _, _| previews::enter(&s, &app, &btn));
        let s = shared.clone();
        motion.connect_leave(move |_| previews::send(&s, alder_shell_model::preview::Event::Leave));
        b.add_controller(motion);
    }

    let it = item.clone();
    let s = shared.clone();
    b.connect_clicked(move |_| {
        previews::send(&s, alder_shell_model::preview::Event::Click);
        let action = it.click();
        tracing::debug!("click {}: {:?}", it.app, action);
        match action {
            ClickAction::Activate(w) => {
                let kwin = s.borrow().kwin.clone();
                if let Some(k) = kwin {
                    k.borrow().activate(w);
                }
            }
            ClickAction::Minimize(w) => {
                let kwin = s.borrow().kwin.clone();
                if let Some(k) = kwin {
                    k.borrow().minimize(w);
                }
            }
            ClickAction::Launch(app) => launch::launch(&app),
        }
    });
    // Middle click opens a new window of the app.
    let mid = gtk::GestureClick::new();
    mid.set_button(2);
    let app = item.app.clone();
    mid.connect_released(move |_, _, _, _| launch::launch(&app));
    b.add_controller(mid);
    // Right click offers to pin the app to the bar or take it off.
    let menu = gtk::GestureClick::new();
    menu.set_button(3);
    let (s, it_for_menu, btn) = (shared.clone(), item.clone(), b.clone());
    menu.connect_pressed(move |g, _, _, _| {
        g.set_state(gtk::EventSequenceState::Claimed);
        jumplist::menu(&s, &it_for_menu, &btn);
    });
    b.add_controller(menu);
    b
}

fn pager_widgets(entries: &[PagerEntry], names: bool, shared: &Shared) -> Vec<gtk::Widget> {
    entries
        .iter()
        .map(|e| {
            if e.current {
                let l = gtk::Label::new(Some(&e.name));
                l.add_css_class("current");
                l.set_valign(gtk::Align::Center);
                l.upcast()
            } else if names {
                // The option: every workspace by name.
                let b = gtk::Button::with_label(&e.name);
                b.add_css_class("dot-btn");
                b.add_css_class("named");
                b.set_valign(gtk::Align::Center);
                let (id, s) = (e.id, shared.clone());
                b.connect_clicked(move |_| {
                    let kwin = s.borrow().kwin.clone();
                    if let Some(k) = kwin {
                        k.borrow().activate_desktop(id);
                    }
                });
                b.upcast()
            } else {
                let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                dot.add_css_class("dot");
                if !e.occupied {
                    dot.add_css_class("vacant");
                }
                dot.set_valign(gtk::Align::Center);
                let b = gtk::Button::new();
                b.add_css_class("dot-btn");
                b.set_child(Some(&dot));
                b.set_tooltip_text(Some(&e.name));
                let (id, s) = (e.id, shared.clone());
                b.connect_clicked(move |_| {
                    let kwin = s.borrow().kwin.clone();
                    if let Some(k) = kwin {
                        k.borrow().activate_desktop(id);
                    }
                });
                b.upcast()
            }
        })
        .collect()
}

/// The icon button of `app` in the bar, if it is there.
pub(crate) fn button_for(shared: &Shared, app: &alder_shell_model::AppId) -> Option<gtk::Button> {
    let a = shared.borrow();
    let bar = a.bar.as_ref()?;
    let mut child = bar.tasks.first_child();
    while let Some(w) = child {
        if w.widget_name() == app.as_str() {
            return w.downcast::<gtk::Button>().ok();
        }
        child = w.next_sibling();
    }
    None
}

/// Redraw what changed.
///
/// The widgets are touched with no borrow of the shared state held: removing the icon under the
/// pointer sends the cards' `leave` event, which comes back into the app (#847).
pub fn refresh(shared: &Shared) {
    let (items, entries, active_grove, progress, bar, names, grid_button, percent, windows) = {
        let a = shared.borrow();
        let Some(bar) = a.bar.clone() else { return };
        let items = a.list.taskbar(&a.pins);
        let focused = items
            .iter()
            .find_map(|item| item.focused)
            .and_then(|id| a.list.get(id));
        let active_grove = grove_pill::resolve(focused.as_ref(), &a.groves);
        (
            items,
            pager(&a.desktops, &a.list),
            active_grove,
            a.progress.clone(),
            bar,
            a.pager_names,
            a.grid_button,
            a.battery_percent,
            a.list.len(),
        )
    };
    let items_changed = bar.shown.borrow().0 != items;
    let progress_changed = *bar.shown_progress.borrow() != progress;
    if items_changed {
        tracing::debug!(
            "window list: {} windows, {} icons: {}",
            windows,
            items.len(),
            items
                .iter()
                .map(|i| format!(
                    "{}x{}{}",
                    i.app,
                    i.windows.len(),
                    if i.focused.is_some() { "*" } else { "" }
                ))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    if items_changed || progress_changed {
        while let Some(c) = bar.tasks.first_child() {
            bar.tasks.remove(&c);
        }
        for item in &items {
            bar.tasks
                .append(&task_button(item, progress.get(&item.app), shared));
        }
    }
    bar.grid.set_visible(grid_button);
    if bar.battery_percent.replace(percent) != percent {
        (bar.draw_status)();
    }
    if bar.shown.borrow().1 != entries || bar.shown_names.get() != names {
        while let Some(c) = bar.pager.first_child() {
            bar.pager.remove(&c);
        }
        for w in pager_widgets(&entries, names, shared) {
            bar.pager.append(&w);
        }
    }
    if *bar.shown_grove.borrow() != active_grove {
        if let Some(g) = &active_grove {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            row.set_valign(gtk::Align::Center);
            if let Ok(letter) = Monogram::new(g.monogram) {
                row.append(&alder_ui::widgets::monogram(
                    letter,
                    g.dye,
                    MonogramSize::Row,
                ));
            }
            let name = gtk::Label::new(Some(&g.name));
            name.add_css_class("grove-name");
            row.append(&name);
            let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            dot.add_css_class("grove-dot");
            if g.running {
                dot.add_css_class("ok");
            }
            dot.set_valign(gtk::Align::Center);
            row.append(&dot);
            bar.grove_pill.set_child(Some(&row));
            bar.grove_pill
                .set_tooltip_text(Some(&format!("Active grove: {}", g.name)));
            bar.grove_sep.set_visible(true);
            bar.grove_pill.set_visible(true);
        } else {
            bar.grove_sep.set_visible(false);
            bar.grove_pill.set_visible(false);
            bar.grove_pill.set_child(None::<&gtk::Widget>);
        }
        *bar.shown_grove.borrow_mut() = active_grove;
    }
    bar.shown_names.set(names);
    *bar.shown.borrow_mut() = (items, entries);
    *bar.shown_progress.borrow_mut() = progress;
    if items_changed {
        previews::on_windows_changed(shared);
    }
}

/// The launcher is another process: `dev.alderlinux.Launcher`, reached through its exported actions.
/// The mark opens the search panel, the grid button the full-screen grid; each shows as pressed
/// while its surface is open (the launcher's read-only `mode` state says which).
fn wire_launcher(mark: &gtk::Button, grid: &gtk::Button) {
    let conn = match gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("no session bus: {e}");
            return;
        }
    };
    let group = gio::DBusActionGroup::get(&conn, Some(LAUNCHER), LAUNCHER_PATH);
    for (button, action) in [(mark, "toggle-search"), (grid, "toggle-grid")] {
        let g = group.clone();
        button.connect_clicked(move |_| g.activate_action(action, None));
    }
    let (m, gr) = (mark.clone(), grid.clone());
    let show = move |mode: &str| {
        m.set_css_classes(&css_classes(&m, mode == "search"));
        gr.set_css_classes(&css_classes(&gr, mode == "grid"));
    };
    let s = show.clone();
    group.connect_action_state_changed(Some("mode"), move |_, _, state| {
        if let Some(m) = state.str() {
            s(m);
        }
    });
    // Listing the actions is what makes GIO describe the group, which also starts the launcher
    // through its D-Bus activation file, so the first click is as fast as the second.
    group.list_actions();
}

thread_local! {
    /// Weak handle to the bar's status-icon redraw closure on the GTK main thread, woken by
    /// event-driven background subscriptions (`pactl subscribe`, #1475).
    static STATUS_REDRAW: std::cell::RefCell<Option<Weak<dyn Fn()>>> =
        const { std::cell::RefCell::new(None) };
}

/// Coalesces bursts of background sound notifications (e.g., holding a volume key) into a single
/// scheduled main-thread redraw.
#[derive(Clone, Default)]
struct RedrawCoalescer {
    pending: Arc<AtomicBool>,
}

impl RedrawCoalescer {
    /// Returns `true` when the caller should schedule a main-thread pass; subsequent calls before
    /// [`finish`](Self::finish) coalesce into the pending pass.
    fn try_schedule(&self) -> bool {
        !self.pending.swap(true, Ordering::AcqRel)
    }

    /// Marks the scheduled pass as started so any event arriving afterward schedules a new pass.
    fn finish(&self) {
        self.pending.store(false, Ordering::Release);
    }
}

/// The status group: the network, volume and battery icons in one button. A click opens quick
/// settings (`dev.alderlinux.QuickSettings`); the button shows pressed while the panel is open. The
/// icons are read when the bar starts, when the system or sound server reports a change, and when
/// the panel closes.
fn wire_status(
    button: &gtk::Button,
    icons: &gtk::Box,
    percent: &Rc<std::cell::Cell<bool>>,
) -> (Rc<dyn Fn()>, Option<alder_system::sound::Running>) {
    let sys = alder_system::System::connect();
    let draw = {
        let (icons, sys, percent) = (icons.clone(), sys.clone(), percent.clone());
        move || {
            let wifi = sys.as_ref().map_or(Wifi::Absent, |s| s.wifi());
            let volume = alder_system::volume().unwrap_or(Volume {
                percent: 0,
                muted: true,
            });
            let battery = sys.as_ref().and_then(|s| s.battery());
            while let Some(c) = icons.first_child() {
                icons.remove(&c);
            }
            for name in status_icons(&wifi, volume, battery) {
                let img = alder_ui::widgets::icon(&name);
                let is_battery = name.as_str().starts_with("battery");
                img.set_pixel_size(if is_battery {
                    BATTERY_GLYPH
                } else {
                    STATUS_GLYPH
                });
                match battery.filter(|_| is_battery && percent.get()) {
                    Some(battery) => {
                        let both = gtk::Box::new(gtk::Orientation::Horizontal, 4);
                        both.append(&img);
                        both.append(&gtk::Label::new(Some(&battery.lines().0)));
                        icons.append(&both);
                    }
                    None => icons.append(&img),
                }
            }
        }
    };
    draw();
    if let Some(s) = &sys {
        let d = draw.clone();
        s.watch(move || {
            let d = d.clone();
            glib::idle_add_local_once(d);
        });
    }
    let redraw: Rc<dyn Fn()> = Rc::new(draw.clone());
    STATUS_REDRAW.with(|slot| *slot.borrow_mut() = Some(Rc::downgrade(&redraw)));
    // Event-driven `pactl subscribe` (no polling timer, zero idle wakeups) so volume/mute keys
    // and external apps update the taskbar volume icon immediately (#1475).
    let coalescer = RedrawCoalescer::default();
    let sound_sub = alder_system::sound::subscribe(move || {
        if coalescer.try_schedule() {
            let done = coalescer.clone();
            glib::MainContext::default().invoke(move || {
                done.finish();
                let cb = STATUS_REDRAW.with(|slot| slot.borrow().as_ref().and_then(Weak::upgrade));
                if let Some(cb) = cb {
                    cb();
                }
            });
        }
    });
    let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return (redraw, sound_sub);
    };
    let group = gio::DBusActionGroup::get(&conn, Some(QUICK_SETTINGS), QUICK_SETTINGS_PATH);
    let g = group.clone();
    button.connect_clicked(move |_| g.activate_action("toggle", None));
    let b = button.clone();
    group.connect_action_state_changed(Some("mode"), move |_, _, state| {
        let open = state.str() == Some("open");
        if open {
            b.add_css_class("pressed");
        } else {
            b.remove_css_class("pressed");
            draw();
        }
    });
    group.list_actions();
    (redraw, sound_sub)
}

fn css_classes(b: &gtk::Button, pressed: bool) -> Vec<&'static str> {
    let mut v = vec!["tb-btn"];
    for c in ["tb-mark", "tb-grid"] {
        if b.has_css_class(c) {
            v.push(c);
        }
    }
    if pressed {
        v.push("pressed");
    }
    v
}

/// The clock button: a click toggles the notification centre (`dev.alderlinux.Notifyd`, the same
/// process as the toasts). The service's read-only states say what to show beside the clock: the
/// unread `count`, or the moon while `dnd` is on, and `mode` presses the button while open.
fn wire_notifications(button: &gtk::Button, count: &gtk::Label, moon: &gtk::Image) {
    let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    let group = gio::DBusActionGroup::get(&conn, Some(NOTIFYD), NOTIFYD_PATH);
    let g = group.clone();
    button.connect_clicked(move |_| g.activate_action("toggle", None));
    let sync = {
        let (group, button, count, moon) =
            (group.clone(), button.clone(), count.clone(), moon.clone());
        move || {
            let n = group
                .action_state("count")
                .and_then(|v| v.get::<i32>())
                .unwrap_or(0);
            let dnd = group
                .action_state("dnd")
                .and_then(|v| v.get::<bool>())
                .unwrap_or(false);
            let open = group
                .action_state("mode")
                .is_some_and(|v| v.str() == Some("open"));
            moon.set_visible(dnd);
            count.set_visible(!dnd && n > 0);
            count.set_text(&if n > 99 {
                "99+".to_owned()
            } else {
                n.to_string()
            });
            if open {
                button.add_css_class("pressed");
            } else {
                button.remove_css_class("pressed");
            }
        }
    };
    let s = sync.clone();
    group.connect_action_added(None, move |_, _| s());
    let s = sync.clone();
    group.connect_action_state_changed(None, move |_, _, _| s());
    // Listing the actions describes the group and starts the service if it is not running.
    group.list_actions();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redraw_coalescer_merges_bursts_and_rearms_after_dispatch() {
        let coalescer = RedrawCoalescer::default();
        assert!(coalescer.try_schedule());
        assert!(!coalescer.try_schedule());
        assert!(!coalescer.try_schedule());
        coalescer.finish();
        assert!(coalescer.try_schedule());
        assert!(!coalescer.try_schedule());
    }
}
