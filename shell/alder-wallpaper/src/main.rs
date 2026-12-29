//! `alder-wallpaper`: one background layer surface per monitor showing the wallpaper, scaled to
//! cover. KWin draws no wallpaper without Plasma's shell (Phase 0 findings), so the shell does.
//!
//! The picture follows the sun: Fen at dawn by day, at dusk for the hour either side of sunset,
//! at night after that (`design/assets/wallpapers/fen-{dawn,dusk,night}.svg`, installed under
//! /usr/share/backgrounds/alder/). Which one is decided by `alder-daylight` from the system
//! timezone's coordinates; this file only reads the clock and the timezone, draws, and crossfades
//! (1.5 s) when the mood changes. A picture is decoded off the main thread before it fades in, so
//! the fade is only compositing; until the first one is decoded the surface is the paper colour. It re-evaluates every 30 s, when logind reports a resume from
//! suspend, and when the timezone changes (timedated's property change, or `/etc/localtime`
//! moving), so a changed clock or zone is picked up at once and never later than 30 s.
//!
//! What is shown comes from `~/.config/alder/appearance.toml`, `[wallpaper]`: `mood`
//! (`automatic`, `dawn`, `dusk` or `night`) and `file` (a picture of your own, which turns the
//! schedule off). The file is followed while the shell runs: a change crossfades to the new
//! picture, a mistake in the file changes nothing (alder-config keeps the last good value).
//!
//! Environment, for tests and fixtures only (they win over the file and stop it being followed):
//! - `ALDER_WALLPAPER=<file>` pins that single picture and turns the schedule off.
//! - `ALDER_WALLPAPER_MOOD=auto|dawn|dusk|night` pins `Choice::Automatic` or one mood.
//! - `ALDER_WALLPAPER_DIR=<dir>` replaces /usr/share/backgrounds/alder (also with the file).
//!
//! If the picture cannot be loaded the surface is the paper colour from the tokens, never black.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use alder_config::ConfigStore as _;
use alder_domain::daylight::{Choice, Mood, Place, Schedule, UnixSecs, place_for_zone};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, Layer, LayerShell};

const DEFAULT_DIR: &str = "/usr/share/backgrounds/alder";
const CROSSFADE_MS: u32 = 1500;
const TICK_SECONDS: u32 = 30;
/// Bounded exponential backoff when decoding or reading a wallpaper fails or times out (#1498).
const RETRY_DELAYS: [Duration; 5] = [
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
    Duration::from_secs(15),
    Duration::from_secs(30),
];
const LOAD_TIMEOUT: Duration = Duration::from_secs(60);

/// Result of reporting a load failure or timeout to [`RetryState`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RetryOutcome {
    /// The failure belonged to a superseded attempt or target; ignore it.
    Stale,
    /// Schedule another attempt under this generation after `delay`.
    Retry { generation: u64, delay: Duration },
    /// Every retry in [`RETRY_DELAYS`] has been spent for the current target.
    Exhausted,
}

/// Bounded retry state for the currently requested `(epoch, mood)` wallpaper.
/// Changing the target (source, config, file, or mood) or completing a load resets the attempt
/// count and advances `generation` so any earlier in-flight decode or timer becomes a no-op.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct RetryState {
    generation: u64,
    target: Option<(u32, Mood)>,
    failures: usize,
}

impl RetryState {
    /// Start loading a new `(epoch, mood)` target with a fresh retry budget.
    fn begin_target(&mut self, epoch: u32, mood: Mood) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.target = Some((epoch, mood));
        self.failures = 0;
        self.generation
    }

    fn is_current(&self, generation: u64, epoch: u32, mood: Mood) -> bool {
        self.generation == generation && self.target == Some((epoch, mood))
    }

    /// Accept a decoded texture if `(epoch, mood)` is still the requested target, clearing any
    /// pending retry timer by advancing `generation`.
    fn on_success(&mut self, epoch: u32, mood: Mood) -> bool {
        if self.target != Some((epoch, mood)) {
            return false;
        }
        self.failures = 0;
        self.generation = self.generation.wrapping_add(1);
        true
    }

    /// Record a failed or timed-out attempt for `(generation, epoch, mood)`.
    fn on_failure(&mut self, generation: u64, epoch: u32, mood: Mood) -> RetryOutcome {
        if !self.is_current(generation, epoch, mood) {
            return RetryOutcome::Stale;
        }
        if let Some(&delay) = RETRY_DELAYS.get(self.failures) {
            self.failures = self.failures.saturating_add(1);
            self.generation = self.generation.wrapping_add(1);
            RetryOutcome::Retry {
                generation: self.generation,
                delay,
            }
        } else {
            self.generation = self.generation.wrapping_add(1);
            RetryOutcome::Exhausted
        }
    }
}

/// What is drawn: one picture, or the scheduled moods.
#[derive(Clone, Debug, PartialEq)]
enum Source {
    Pinned(PathBuf),
    Moods { dir: PathBuf, choice: Choice },
}

fn wallpaper_dir() -> PathBuf {
    std::env::var_os("ALDER_WALLPAPER_DIR")
        .map_or_else(|| PathBuf::from(DEFAULT_DIR), PathBuf::from)
}

impl Source {
    /// The environment's choice, if it makes one (tests and fixtures only).
    fn from_env() -> Option<Source> {
        if let Some(file) = std::env::var_os("ALDER_WALLPAPER") {
            return Some(Source::Pinned(PathBuf::from(file)));
        }
        let mood = std::env::var("ALDER_WALLPAPER_MOOD").ok()?;
        let choice = Choice::parse(&mood).unwrap_or_default();
        Some(Source::Moods {
            dir: wallpaper_dir(),
            choice,
        })
    }

    /// What `appearance.toml` says.
    fn from_config(config: &alder_config::Config, dir: PathBuf) -> Source {
        use alder_config::areas::appearance;
        let file = config.text(&appearance::WALLPAPER_FILE);
        if !file.is_empty() {
            return Source::Pinned(PathBuf::from(file));
        }
        let choice = Choice::parse(&config.text(&appearance::WALLPAPER_MOOD)).unwrap_or_default();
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
    source: RefCell<Source>,
    /// Bumped when the source changes, so the pictures of the old one are not reused.
    epoch: Cell<u32>,
    stacks: RefCell<Vec<gtk::Stack>>,
    shown: Cell<Option<Mood>>,
    /// The picture on show, decoded, for a surface that appears later (a monitor plugged in).
    current: RefCell<Option<(u32, Mood, gdk::Texture)>>,
    /// Bounded retry schedule for the active load target.
    retry: RefCell<RetryState>,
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
        match &*self.source.borrow() {
            Source::Pinned(file) => file.clone(),
            Source::Moods { dir, .. } => dir.join(format!("fen-{mood}.svg")),
        }
    }

    fn first_mood(&self) -> Mood {
        let choice = match &*self.source.borrow() {
            Source::Moods { choice, .. } => Some(*choice),
            Source::Pinned(_) => None,
        };
        choice.map_or(Mood::Dawn, |c| self.mood(c))
    }

    /// The source changed: crossfade to its picture, and drop the old pictures once they have
    /// faded out.
    fn replace_source(self: &Rc<Self>, source: Source) {
        if *self.source.borrow() == source {
            return;
        }
        *self.source.borrow_mut() = source;
        let old = self.epoch.get();
        self.epoch.set(old.wrapping_add(1));
        let mood = self.first_mood();
        self.show(mood);
    }

    /// Show `mood` on every stack, crossfading from what was there.
    ///
    /// The picture is decoded first, off the main thread: the pictures are 3840 x 2400 SVGs with
    /// filters, and decoding one inside the first frame of the fade stalled the frame clock for
    /// about two seconds, longer than the 1.5 s fade, so the fade was never seen (#307).
    fn show(self: &Rc<Self>, mood: Mood) {
        self.shown.set(Some(mood));
        let epoch = self.epoch.get();
        let generation = self.retry.borrow_mut().begin_target(epoch, mood);
        self.attempt_load(generation, epoch, mood);
    }

    fn attempt_load(self: &Rc<Self>, generation: u64, epoch: u32, mood: Mood) {
        if !self.retry.borrow().is_current(generation, epoch, mood) {
            return;
        }
        let file = self.file_for(mood);
        if !file.exists() {
            tracing::warn!("{} does not exist", file.display());
            self.handle_failure(generation, epoch, mood, &file);
            return;
        }
        // Guard against slow I/O stalling the decoder indefinitely at session start (#1498).
        let timeout_slot: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let timeout_for_cb = Rc::clone(&timeout_slot);
        let state_timeout = self.clone();
        let file_timeout = file.clone();
        let timeout_id = glib::timeout_add_local_once(LOAD_TIMEOUT, move || {
            timeout_for_cb.borrow_mut().take();
            if state_timeout
                .retry
                .borrow()
                .is_current(generation, epoch, mood)
            {
                tracing::warn!(
                    "{}: timed out after {} s",
                    file_timeout.display(),
                    LOAD_TIMEOUT.as_secs()
                );
                state_timeout.handle_failure(generation, epoch, mood, &file_timeout);
            }
        });
        *timeout_slot.borrow_mut() = Some(timeout_id);

        let state = self.clone();
        alder_ui::tasks::spawn_local(async move {
            let path = file.clone();
            let loaded =
                alder_ui::tasks::spawn_blocking(move || gdk::Texture::from_filename(&path)).await;
            let timeout_id = timeout_slot.borrow_mut().take();
            if let Some(id) = timeout_id {
                id.remove();
            }
            match loaded {
                Ok(Ok(texture)) => {
                    // A newer change may have arrived while this one was decoding.
                    if state.retry.borrow_mut().on_success(epoch, mood) {
                        state.apply(epoch, mood, &texture);
                    }
                }
                Ok(Err(e)) => {
                    tracing::warn!("{}: {e}", file.display());
                    state.handle_failure(generation, epoch, mood, &file);
                }
                Err(_) => {
                    tracing::warn!("{}: the decoder stopped", file.display());
                    state.handle_failure(generation, epoch, mood, &file);
                }
            }
        });
    }

    fn handle_failure(self: &Rc<Self>, generation: u64, epoch: u32, mood: Mood, file: &Path) {
        let outcome = self.retry.borrow_mut().on_failure(generation, epoch, mood);
        match outcome {
            RetryOutcome::Retry {
                generation: next_gen,
                delay,
            } => {
                tracing::info!("{}: retrying in {} s", file.display(), delay.as_secs());
                let state = self.clone();
                glib::timeout_add_local_once(delay, move || {
                    state.attempt_load(next_gen, epoch, mood);
                });
            }
            RetryOutcome::Exhausted => {
                tracing::error!(
                    "{}: giving up after {} retries",
                    file.display(),
                    RETRY_DELAYS.len()
                );
            }
            RetryOutcome::Stale => {}
        }
    }

    /// Put an already decoded picture on every stack; the fade is then only compositing.
    fn apply(&self, epoch: u32, mood: Mood, texture: &gdk::Texture) {
        *self.current.borrow_mut() = Some((epoch, mood, texture.clone()));
        let stacks = self.stacks.borrow().clone();
        for stack in &stacks {
            Self::add_picture(stack, epoch, mood, texture);
            // Drop the pictures that have faded out, so only one 3840 x 2400 picture is held.
            let stack = stack.clone();
            glib::timeout_add_local_once(
                std::time::Duration::from_millis(u64::from(CROSSFADE_MS) + 200),
                move || {
                    let keep = stack.visible_child();
                    let mut child = stack.first_child();
                    while let Some(w) = child {
                        child = w.next_sibling();
                        if Some(&w) != keep.as_ref() {
                            stack.remove(&w);
                        }
                    }
                },
            );
        }
    }

    fn add_picture(stack: &gtk::Stack, epoch: u32, mood: Mood, texture: &gdk::Texture) {
        let name = format!("{epoch}-{}", mood.name());
        if stack.child_by_name(&name).is_none() {
            let picture = gtk::Picture::for_paintable(texture);
            picture.set_content_fit(gtk::ContentFit::Cover);
            stack.add_named(&picture, Some(&name));
        }
        stack.set_visible_child_name(&name);
    }

    /// Re-read the clock and zone, and change the picture if the mood moved.
    fn evaluate(self: &Rc<Self>) {
        let choice = match &*self.source.borrow() {
            Source::Moods { choice, .. } => *choice,
            Source::Pinned(_) => return,
        };
        let mood = self.mood(choice);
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
    // The first picture appears at once, when it is decoded; only a later change fades. Until
    // then the surface is the paper colour.
    state.stacks.borrow_mut().push(stack.clone());
    let current = state.current.borrow().clone();
    match current {
        Some((epoch, mood, texture)) if epoch == state.epoch.get() => {
            State::add_picture(&stack, epoch, mood, &texture);
        }
        _ if state.shown.get().is_none() => state.show(state.first_mood()),
        _ => {}
    }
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
        let sleep = conn.subscribe_to_signal(
            Some("org.freedesktop.login1"),
            Some("org.freedesktop.login1.Manager"),
            Some("PrepareForSleep"),
            Some("/org/freedesktop/login1"),
            None,
            gio::DBusSignalFlags::NONE,
            move |signal| {
                let args = signal.parameters;
                // (b): true as the machine goes to sleep, false as it wakes.
                if args.child_value(0).get::<bool>() == Some(false) {
                    s.evaluate();
                }
            },
        );
        let s = state.clone();
        let tz = conn.subscribe_to_signal(
            Some("org.freedesktop.timedate1"),
            Some("org.freedesktop.DBus.Properties"),
            Some("PropertiesChanged"),
            Some("/org/freedesktop/timedate1"),
            None,
            gio::DBusSignalFlags::NONE,
            move |_| s.evaluate(),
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
    {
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
    let fixed = Source::from_env();
    let store = alder_config_gio::Store::open();
    let (config, _diagnostics) = store.get(&alder_config::areas::appearance::SCHEMA);
    let source = fixed
        .clone()
        .unwrap_or_else(|| Source::from_config(&config, wallpaper_dir()));
    let state = Rc::new(State {
        source: RefCell::new(source),
        epoch: Cell::new(0),
        stacks: RefCell::new(Vec::new()),
        shown: Cell::new(None),
        current: RefCell::new(None),
        retry: RefCell::new(RetryState::default()),
        zone: RefCell::new(None),
        place: Cell::new(None),
    });
    let app = gtk::Application::builder()
        .application_id("dev.alderlinux.Wallpaper")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let following = RefCell::new(None);
    app.connect_activate(move |app| {
        activate(app, &state);
        if fixed.is_none() {
            let s = state.clone();
            *following.borrow_mut() = Some(store.follow(
                &alder_config::areas::appearance::SCHEMA,
                move |update| {
                    s.replace_source(Source::from_config(&update.config, wallpaper_dir()))
                },
            ));
        }
    });
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_config::areas::appearance;
    use alder_config::{Layer, Source as Layered, resolve};

    fn from_text(text: &str) -> Source {
        let layers = [Layer {
            source: Layered::User,
            text,
        }];
        let (config, _) = resolve(&appearance::SCHEMA, &layers);
        Source::from_config(&config, PathBuf::from("/d"))
    }

    #[test]
    fn a_fresh_desk_follows_the_schedule() {
        assert_eq!(
            from_text(""),
            Source::Moods {
                dir: PathBuf::from("/d"),
                choice: Choice::Automatic
            }
        );
    }

    #[test]
    fn a_mood_in_the_file_is_pinned_and_a_file_wins_over_it() {
        assert_eq!(
            from_text("[wallpaper]\nmood = \"dusk\"\n"),
            Source::Moods {
                dir: PathBuf::from("/d"),
                choice: Choice::Fixed(Mood::Dusk)
            }
        );
        assert_eq!(
            from_text("[wallpaper]\nmood = \"dusk\"\nfile = \"/p/me.png\"\n"),
            Source::Pinned(PathBuf::from("/p/me.png"))
        );
    }

    #[test]
    fn retry_schedule_is_bounded_exponential_and_stops() {
        let mut retry = RetryState::default();
        let mut gen_id = retry.begin_target(0, Mood::Dawn);
        let mut seen_delays = Vec::new();
        loop {
            match retry.on_failure(gen_id, 0, Mood::Dawn) {
                RetryOutcome::Retry { generation, delay } => {
                    seen_delays.push(delay);
                    gen_id = generation;
                }
                RetryOutcome::Exhausted => break,
                RetryOutcome::Stale => panic!("unexpected stale outcome"),
            }
        }
        assert_eq!(seen_delays, RETRY_DELAYS);
        assert!(RETRY_DELAYS.is_sorted());
        // Reporting the exhausted attempt a second time is ignored as stale.
        assert_eq!(retry.on_failure(gen_id, 0, Mood::Dawn), RetryOutcome::Stale);
    }

    #[test]
    fn retry_resets_on_mood_and_source_change_and_ignores_stale_attempts() {
        let mut retry = RetryState::default();
        let first = retry.begin_target(0, Mood::Dawn);
        let RetryOutcome::Retry {
            generation: second,
            delay,
        } = retry.on_failure(first, 0, Mood::Dawn)
        else {
            panic!("expected first retry");
        };
        assert_eq!(delay, Duration::from_secs(2));
        // A late failure from the timed-out first attempt must not advance or re-schedule retries.
        assert_eq!(retry.on_failure(first, 0, Mood::Dawn), RetryOutcome::Stale);
        assert!(retry.is_current(second, 0, Mood::Dawn));

        // Mood change resets backoff to the first delay and invalidates the previous generation.
        let dusk = retry.begin_target(0, Mood::Dusk);
        assert!(!retry.is_current(second, 0, Mood::Dawn));
        assert_eq!(retry.on_failure(second, 0, Mood::Dawn), RetryOutcome::Stale);
        assert_eq!(
            retry.on_failure(dusk, 0, Mood::Dusk),
            RetryOutcome::Retry {
                generation: dusk.wrapping_add(1),
                delay: Duration::from_secs(2),
            }
        );

        // Source/config/file change bumps epoch and resets backoff again.
        let pinned = retry.begin_target(1, Mood::Dusk);
        assert!(!retry.on_success(0, Mood::Dusk));
        assert_eq!(
            retry.on_failure(pinned, 1, Mood::Dusk),
            RetryOutcome::Retry {
                generation: pinned.wrapping_add(1),
                delay: Duration::from_secs(2),
            }
        );
    }

    #[test]
    fn success_cancels_pending_retry_and_rejects_old_targets() {
        let mut retry = RetryState::default();
        let first = retry.begin_target(0, Mood::Dawn);
        let RetryOutcome::Retry {
            generation: scheduled_retry,
            ..
        } = retry.on_failure(first, 0, Mood::Dawn)
        else {
            panic!("expected retry");
        };
        // If the slow decode finishes before the retry timer fires, apply it and cancel the retry.
        assert!(retry.on_success(0, Mood::Dawn));
        assert!(!retry.is_current(scheduled_retry, 0, Mood::Dawn));
        assert_eq!(
            retry.on_failure(scheduled_retry, 0, Mood::Dawn),
            RetryOutcome::Stale
        );
    }
}
