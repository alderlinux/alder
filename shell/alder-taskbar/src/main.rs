//! `alder-taskbar`: the docked, full-width, frosted bar of design v3 (`03-taskbar.png`,
//! `m1-1-desk.png`): the Alder mark, the pager, one icon per app with its marks, the clock.
//!
//! Presentation only. What the bar shows is `alder_shell_model`'s `taskbar()` and `pager()`; what a
//! click does is `TaskbarItem::click()`; the window list and desktops come from `alder-kwin` through
//! a file descriptor the GLib main loop watches, so nothing polls. Every colour, size, radius and
//! font is a token, through `alder-ui`'s stylesheet.

mod bar;
mod grove_pill;
mod jumplist;
mod launch;
mod launcher_entry;
mod pinning;
mod previews;
mod settings;
mod sni;
mod tray;

use alder_taskbar::screencast;

use std::cell::RefCell;
use std::rc::Rc;

use alder_kwin::{Event, KwinWindows};
use alder_shell_model::{AppId, Desktops, WindowList};
use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;

/// What the bar keeps. Everything here can be rebuilt from the compositor.
pub(crate) struct App {
    pub list: WindowList,
    pub desktops: Desktops,
    /// The pins that name an installed app, in order: what the bar shows.
    pub pins: Vec<AppId>,
    /// The configured pins as written, installed or not: what a pin or unpin edits.
    pub configured: Vec<String>,
    /// `$ALDER_PINS` is set: the pins are fixed (tests and fixtures only) and the menu is off.
    pub pins_fixed: bool,
    pub store: Rc<alder_config_gio::Store>,
    pub kwin: Option<Rc<RefCell<KwinWindows>>>,
    pub bar: Option<Rc<bar::Bar>>,
    pub hover: alder_shell_model::preview::Hover,
    pub previews: Option<previews::Previews>,
    /// Progress and counts apps report through the launcher-entry signal.
    pub progress: alder_shell_model::progress::Entries,
    /// `taskbar.grid_button` and `taskbar.pager_names` of `desk.toml`.
    pub grid_button: bool,
    pub pager_names: bool,
    /// `taskbar.battery_percent` of `desk.toml`.
    pub battery_percent: bool,
    /// Cached grove metadata and app origins for the ambient active-grove pill.
    pub groves: grove_pill::GroveIndex,
}

pub(crate) type Shared = Rc<RefCell<App>>;

impl App {
    fn apply(&mut self, ev: Event) {
        match ev {
            Event::Window(w) => self.list.apply(w),
            Event::Desktop(d) => self.desktops.apply(d),
        }
    }
}

fn watch(shared: &Shared, fd: std::os::fd::RawFd) {
    let s = shared.clone();
    glib_unix::unix_fd_add_local(
        fd,
        glib::IOCondition::IN | glib::IOCondition::ERR | glib::IOCondition::HUP,
        move |_, cond| {
            if cond.intersects(glib::IOCondition::ERR | glib::IOCondition::HUP) {
                tracing::error!("compositor connection lost; exiting");
                std::process::exit(1);
            }
            let kwin = s.borrow().kwin.clone();
            let events = kwin.map(|k| k.borrow_mut().dispatch());
            match events {
                Some(Ok(evs)) => {
                    for ev in evs {
                        s.borrow_mut().apply(ev);
                    }
                    bar::refresh(&s);
                }
                Some(Err(e)) => {
                    tracing::warn!("window list: {e}");
                    std::process::exit(1);
                }
                None => {}
            }
            glib::ControlFlow::Continue
        },
    );
}

fn activate(application: &gtk::Application) {
    let blur = alder_ui::blur_enabled();
    alder_ui::install_stylesheet(blur);
    let shared: Shared = Rc::new(RefCell::new(App {
        list: WindowList::new(),
        desktops: Desktops::new(),
        pins: Vec::new(),
        configured: Vec::new(),
        pins_fixed: false,
        store: Rc::new(alder_config_gio::Store::open()),
        kwin: None,
        bar: None,
        hover: alder_shell_model::preview::Hover::Idle,
        previews: None,
        progress: alder_shell_model::progress::Entries::new(),
        grid_button: true,
        pager_names: false,
        battery_percent: false,
        groves: grove_pill::GroveIndex::default(),
    }));
    let following = pinning::follow(&shared);
    launcher_entry::watch(&shared);
    let settings = settings::follow(&shared);
    grove_pill::watch(&shared);
    let previews = previews::Previews::new(&shared);
    shared.borrow_mut().previews = Some(previews);
    let bar = bar::Bar::new(application, &shared);
    shared.borrow_mut().bar = Some(Rc::new(bar));

    match alder_kwin::connect() {
        Ok(mut k) => {
            tracing::info!(
                "window list: bound org_kde_plasma_window_management v{} (desktops: {})",
                k.version,
                k.has_desktops
            );
            for ev in k.take_events() {
                shared.borrow_mut().apply(ev);
            }
            let fd = k.fd();
            shared.borrow_mut().kwin = Some(Rc::new(RefCell::new(k)));
            watch(&shared, fd);
        }
        Err(e) => tracing::warn!("window list unavailable: {e}"),
    }
    bar::refresh(&shared);
    let bar = shared.borrow().bar.clone();
    if let Some(b) = bar {
        b.present();
    }
    open_menu_for_shot(&shared);
    // The closures own the state; keep it for the life of the application.
    // The two followers of `desk.toml` stop when dropped, so they live here too: dropped at the end
    // of this function, the pins and the settings would be read once and never followed.
    let keep = shared.clone();
    application.connect_shutdown(move |_| {
        drop(keep.clone());
        let _ = (&following, &settings);
    });
}

/// `$ALDER_JUMPLIST_OPEN` (an app id) opens that app's jump list a moment after the bar shows.
/// It exists for `cargo xtask shot`, which has no pointer to right-click with; nothing a person
/// sets up should use it.
fn open_menu_for_shot(shared: &Shared) {
    let Some(id) = std::env::var("ALDER_JUMPLIST_OPEN")
        .ok()
        .filter(|v| !v.is_empty())
    else {
        return;
    };
    let shared = shared.clone();
    glib::timeout_add_local_once(std::time::Duration::from_millis(1500), move || {
        let app = alder_shell_model::AppId::new(&id);
        let pins = shared.borrow().pins.clone();
        let item = shared
            .borrow()
            .list
            .taskbar(&pins)
            .into_iter()
            .find(|i| i.app == app);
        let button = bar::button_for(&shared, &app);
        let button_found = button.is_some();
        if let (Some(item), Some(button)) = (item.clone(), button) {
            jumplist::menu(&shared, &item, &button);
        } else {
            tracing::warn!(
                "no taskbar icon for {id}: item {} button {} pins {:?}",
                item.is_some(),
                button_found,
                pins
            );
        }
    });
}

fn main() -> glib::ExitCode {
    // Logging comes first, so everything after it can be diagnosed. It fails only if a logger is
    // already installed, which a fresh process cannot have.
    let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.Taskbar"));
    let application = gtk::Application::builder()
        .application_id("dev.alderlinux.Taskbar")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    application.connect_activate(activate);
    application.run()
}
