//! `alder-wallpaper`: one background layer surface per monitor showing the wallpaper, scaled to
//! cover. KWin draws no wallpaper without Plasma's shell (Phase 0 findings), so the shell does.
//!
//! The picture follows the sun: Fen at dawn by day, at dusk for the hour either side of sunset,
//! at night after that (`design/assets/wallpapers/fen-{dawn,dusk,night}.svg`, installed under
//! /usr/share/backgrounds/alder/). Which one is decided by `alder-daylight` from the system
//! timezone's coordinates; this file only reads the clock and the timezone, draws, and crossfades
//! (1.5 s) when the mood changes. It re-evaluates every 30 s, when logind reports a resume from
//! suspend, and when the timezone changes (timedated's property change, or `/etc/localtime`
//! moving), so a changed clock or zone is picked up at once and never later than 30 s.
//!
//! Environment:
//! - `ALDER_WALLPAPER=<file>` pins that single picture and turns the schedule off.
//! - `ALDER_WALLPAPER_MOOD=auto|dawn|dusk|night` is the hook for Settings (#283, #148):
//!   `Choice::Automatic` or one mood pinned. Settings will set it (or replace this read) later.
//! - `ALDER_WALLPAPER_DIR=<dir>` replaces /usr/share/backgrounds/alder.
//!
//! If the picture cannot be loaded the surface is the paper colour from the tokens, never black.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use alder_daylight::{Choice, Mood, Place, Schedule, UnixSecs, place_for_zone};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, Layer, LayerShell};

const DEFAULT_DIR: &str = "/usr/share/backgrounds/alder";
const CROSSFADE_MS: u32 = 1500;
const TICK_SECONDS: u32 = 30;

/// What is drawn: one picture, or the scheduled moods.
enum Source {
    Pinned(PathBuf),
    Moods { dir: PathBuf, choice: Choice },
}

impl Source {
    fn from_env() -> Source {
        if let Some(file) = std::env::var_os("ALDER_WALLPAPER") {
            return Source::Pinned(PathBuf::from(file));
        }
        let dir = std::env::var_os("ALDER_WALLPAPER_DIR")
            .map_or_else(|| PathBuf::from(DEFAULT_DIR), PathBuf::from);
        let choice = std::env::var("ALDER_WALLPAPER_MOOD")
            .ok()
            .and_then(|v| Choice::parse(&v))
            .unwrap_or_default();
        Source::Moods { dir, choice }
    }
}

/// The timezone name, from `/etc/localtime`'s target or `$TZ`.
fn zone_name() -> Option<String> {
    let link = std::fs::read_link("/etc/localtime").ok()?;
    let link = link.to_string_lossy();
    link.split_once("zoneinfo/").map(|(_, z)| z.to_owned())
}

fn place_of(zone: &str) -> Option<Place> {
    ["zone1970.tab", "zone.tab"].iter().find_map(|t| {
        let table = std::fs::read_to_string(format!("/usr/share/zoneinfo/{t}")).ok()?;
        place_for_zone(zone, &table)
    })
}

struct State {
    source: Source,
    stacks: RefCell<Vec<gtk::Stack>>,
    shown: Cell<Option<Mood>>,
    /// The zone name the cached place was resolved for.
    zone: RefCell<Option<String>>,
    place: Cell<Option<Place>>,
}

impl State {
    fn schedule(&self) -> Schedule {
        let zone = zone_name();
        if *self.zone.borrow() != zone {
            self.place.set(zone.as_deref().and_then(place_of));
            *self.zone.borrow_mut() = zone;
        }
        match self.place.get() {
            Some(place) => Schedule::Solar(place),
            None => {
                let offset = glib::DateTime::now_local()
                    .ok()
                    .and_then(|d| i32::try_from(d.utc_offset().as_seconds()).ok())
                    .unwrap_or(0);
                Schedule::Clock { utc_offset: offset }
            }
        }
    }

    fn mood(&self, choice: Choice) -> Mood {
        let now = UnixSecs(glib::real_time().div_euclid(1_000_000));
        choice.mood(self.schedule().mood_at(now))
    }

    fn file_for(&self, mood: Mood) -> PathBuf {
        match &self.source {
            Source::Pinned(file) => file.clone(),
            Source::Moods { dir, .. } => dir.join(format!("fen-{mood}.svg")),
        }
    }

    /// Show `mood` on every stack, crossfading from what was there.
    fn show(&self, mood: Mood) {
        for stack in self.stacks.borrow().iter() {
            self.show_on(stack, mood);
        }
        self.shown.set(Some(mood));
    }

    fn show_on(&self, stack: &gtk::Stack, mood: Mood) {
        let name = mood.name();
        if stack.child_by_name(name).is_none() {
            let file = gio::File::for_path(self.file_for(mood));
            if !file.query_exists(gio::Cancellable::NONE) {
                tracing::warn!("{} does not exist", file.parse_name());
            }
            let picture = gtk::Picture::for_file(&file);
            picture.set_content_fit(gtk::ContentFit::Cover);
            stack.add_named(&picture, Some(name));
        }
        stack.set_visible_child_name(name);
    }

    /// Re-read the clock and zone, and change the picture if the mood moved.
    fn evaluate(&self) {
        let Source::Moods { choice, .. } = &self.source else {
            return;
        };
        let mood = self.mood(*choice);
        if self.shown.get() != Some(mood) {
            tracing::info!("{mood}");
            self.show(mood);
        }
    }
}

fn surface(app: &gtk::Application, monitor: &gdk::Monitor, state: &Rc<State>) {
    let window = gtk::Window::new();
    window.set_application(Some(app));
    window.add_css_class("alder-wallpaper");
    alder_ui::layer_surface(
        &window,
        "alder-wallpaper",
        Layer::Background,
        &[Edge::Top, Edge::Bottom, Edge::Left, Edge::Right],
    );
    window.set_monitor(Some(monitor));
    // -1: ignore other surfaces' exclusive zones, so the picture runs under the bar.
    window.set_exclusive_zone(-1);
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(CROSSFADE_MS);
    // The first picture appears at once; only a later change fades.
    let mood = state.shown.get().unwrap_or_else(|| match &state.source {
        Source::Moods { choice, .. } => state.mood(*choice),
        Source::Pinned(_) => Mood::Dawn,
    });
    state.show_on(&stack, mood);
    state.stacks.borrow_mut().push(stack.clone());
    window.set_child(Some(&stack));
    window.present();
}

/// Re-evaluate when logind says the machine woke, and when timedated's properties (Timezone,
/// NTP, ...) change. A clock set by hand is caught by the 30 s tick.
fn watch_system_bus(state: &Rc<State>) {
    let state = state.clone();
    gio::bus_get(gio::BusType::System, gio::Cancellable::NONE, move |conn| {
        let Ok(conn) = conn else {
            tracing::warn!("no system bus; relying on the 30 s tick");
            return;
        };
        let s = state.clone();
        let sleep = conn.signal_subscribe(
            Some("org.freedesktop.login1"),
            Some("org.freedesktop.login1.Manager"),
            Some("PrepareForSleep"),
            Some("/org/freedesktop/login1"),
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, args| {
                // (b): true as the machine goes to sleep, false as it wakes.
                if args.child_value(0).get::<bool>() == Some(false) {
                    s.evaluate();
                }
            },
        );
        let s = state.clone();
        let tz = conn.signal_subscribe(
            Some("org.freedesktop.timedate1"),
            Some("org.freedesktop.DBus.Properties"),
            Some("PropertiesChanged"),
            Some("/org/freedesktop/timedate1"),
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, _| s.evaluate(),
        );
        // The subscriptions live as long as the process.
        std::mem::forget((conn, sleep, tz));
    });
}

fn activate(app: &gtk::Application, state: &Rc<State>) {
    alder_ui::install_stylesheet(false);
    let Some(display) = gdk::Display::default() else {
        tracing::warn!("no display");
        return;
    };
    let monitors = display.monitors();
    for i in 0..monitors.n_items() {
        if let Some(m) = monitors
            .item(i)
            .and_then(|o| o.downcast::<gdk::Monitor>().ok())
        {
            surface(app, &m, state);
        }
    }
    // A monitor plugged in later gets its own surface.
    let app2 = app.clone();
    let state2 = state.clone();
    monitors.connect_items_changed(move |list, pos, _removed, added| {
        for i in pos..pos.saturating_add(added) {
            if let Some(m) = list.item(i).and_then(|o| o.downcast::<gdk::Monitor>().ok()) {
                surface(&app2, &m, &state2);
            }
        }
    });
    if matches!(state.source, Source::Moods { .. }) {
        let s = state.clone();
        glib::timeout_add_seconds_local(TICK_SECONDS, move || {
            s.evaluate();
            glib::ControlFlow::Continue
        });
        // The timezone is a symlink; a change replaces it.
        let monitor = gio::File::for_path("/etc/localtime")
            .monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE);
        if let Ok(monitor) = monitor {
            let s = state.clone();
            monitor.connect_changed(move |_, _, _, _| s.evaluate());
            std::mem::forget(monitor);
        }
        watch_system_bus(state);
    }
}

fn main() -> glib::ExitCode {
    // Logging comes first, so everything after it can be diagnosed. It fails only if a logger is
    // already installed, which a fresh process cannot have.
    let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.Wallpaper"));
    let state = Rc::new(State {
        source: Source::from_env(),
        stacks: RefCell::new(Vec::new()),
        shown: Cell::new(None),
        zone: RefCell::new(None),
        place: Cell::new(None),
    });
    let app = gtk::Application::builder()
        .application_id("dev.alderlinux.Wallpaper")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| activate(app, &state));
    app.run()
}
