//! GTK binding for one browser. Selection updates the model and footer in place.
//! A view switch rebuilds the frame, carrying the viewport across separately.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::jobs::{Act, Host, Ui};
use crate::listing::{Anchor, Listing, Rows};
use crate::live::{Live, Reply};
use alder_command::{Chord, CommandId};
use alder_fileops::{DeviceEvent, DeviceId, DeviceState, FsError, Path};
use alder_files_model::jobs::{DeleteAsk, Intent, Make, Next, Settled};
use alder_files_model::{
    self as model, BrowserView, Command, Event, State, WindowView, controls::Controls,
};
use alder_ui::widgets::{self, WindowAction};
use alder_view::{Text, Toast, Tone};
use libadwaita::{
    self as adw, glib,
    gtk::{self, gdk},
    prelude::*,
};

mod bookmark_menu;
mod narrow;
mod trash_page;

pub enum Source {
    #[cfg(feature = "fixture")]
    Sample {
        tree: Rc<alder_fileops::MemFs>,
        service: groves_core::fake::FakeGroves,
        launcher: alder_apps::open::FakeLauncher,
    },
    Live(Live),
}

impl Source {
    fn live(&self) -> Option<&Live> {
        match self {
            #[cfg(feature = "fixture")]
            Self::Sample { .. } => None,
            Self::Live(live) => Some(live),
        }
    }
}

pub struct Browser {
    window: glib::WeakRef<adw::ApplicationWindow>,
    state: RefCell<State>,
    source: Source,
    catalogue: RefCell<Arc<alder_apps::open::Snapshot>>,
    pending: RefCell<Option<Handoff>>,
    reads_in_flight: Cell<u8>,
    queued: RefCell<Option<Read>>,
    grove_watch: Cell<Option<groves_core::port::Subscription>>,
    groves_seq: Cell<u64>,
    /// Watches GTK's bookmarks file for another program's changes (#1236).
    bookmark_watch: RefCell<Option<adw::gio::FileMonitor>>,
    bookmark_ticket: Cell<u32>,
    viewport: RefCell<Option<Viewport>>,
    icons: crate::style::Icons,
    host: Rc<Host>,
    jobs_ui: Ui,
    status: RefCell<Option<gtk::Label>>,
    /// The Trash page, while it is what the window shows instead of a folder (#785).
    trash: RefCell<Option<alder_files_model::trash::TrashPage>>,
    /// The toast on screen, so a redraw of the window (new listing) does not drop it.
    shown: Rc<RefCell<Option<Toast>>>,
    /// Coalesces rapid breakpoint transitions during window resizing (#830).
    layout_seq: Cell<u64>,
    /// Live narrow-mode `NavigationView` while `< 640 px` is active (#830).
    narrow_nav: RefCell<Option<glib::WeakRef<adw::NavigationView>>>,
    /// Live narrow-mode footer widgets updated in place on selection/job changes (#830).
    narrow_foot: RefCell<Option<Rc<narrow::NarrowFootWidgets>>>,
}

struct Viewport {
    rows: Rows,
    adjustment: glib::WeakRef<gtk::Adjustment>,
    prior: Option<Anchor>,
}

/// The toast button that opens the job popover.
const SHOW_JOB: &str = "show-job";

struct Handoff {
    doors: Option<model::doors::Doors>,
    cancelled: Arc<AtomicBool>,
}

struct Read {
    id: model::RequestId,
    path: Path,
}

fn chord(key: gdk::Key, modifiers: gdk::ModifierType) -> Option<Chord> {
    use gdk::ModifierType as M;
    let name = match key {
        gdk::Key::t | gdk::Key::T => "T",
        gdk::Key::n | gdk::Key::N => "N",
        gdk::Key::w | gdk::Key::W => "W",
        gdk::Key::c | gdk::Key::C => "C",
        gdk::Key::x | gdk::Key::X => "X",
        gdk::Key::v | gdk::Key::V => "V",
        gdk::Key::d | gdk::Key::D => "D",
        gdk::Key::F2 => "F2",
        gdk::Key::Delete | gdk::Key::KP_Delete => "Delete",
        gdk::Key::Page_Up => "PageUp",
        gdk::Key::Page_Down => "PageDown",
        gdk::Key::Left => "Left",
        gdk::Key::Right => "Right",
        gdk::Key::Up => "Up",
        gdk::Key::Down => "Down",
        gdk::Key::Return | gdk::Key::KP_Enter => "Enter",
        gdk::Key::BackSpace => "Backspace",
        _ => return None,
    };
    // Shift is part of two chords only: Shift+Delete, which asks before deleting for good, and
    // Ctrl+Shift+N, New folder.
    let shift = modifiers.contains(M::SHIFT_MASK);
    if modifiers.intersects(M::SUPER_MASK | M::META_MASK | M::HYPER_MASK)
        || (shift && name != "Delete" && !(name == "N" && modifiers.contains(M::CONTROL_MASK)))
        || (!shift && name == "N")
    {
        return None;
    }
    let prefix = if modifiers.contains(M::CONTROL_MASK) {
        if modifiers.contains(M::ALT_MASK) {
            return None;
        }
        "Ctrl+"
    } else if modifiers.contains(M::ALT_MASK) {
        "Alt+"
    } else {
        ""
    };
    let shift = if shift { "Shift+" } else { "" };
    Chord::parse(&format!("{prefix}{shift}{name}")).ok()
}

// The kit's Crumb currently has only text and an optional icon. Keep the
// original named button, its target and its accessible label; if the kit's
// structure changes, the ordinary text crumb still works.
fn grove_crumb(header: &gtk::Widget) -> Option<gtk::Button> {
    std::iter::successors(header.first_child(), |w| w.next_sibling())
        .find(|w| w.has_css_class("alder-pathbar"))?
        .first_child()
        .filter(|w| w.has_css_class("alder-crumb"))
        .and_downcast::<gtk::Button>()
}

fn show_grove_chip(header: &gtk::Widget, chip: &alder_view::Chip) {
    if let Some(crumb) = grove_crumb(header) {
        crumb.set_child(Some(&widgets::chip(chip)));
    }
}

fn perform_window_action(window: &glib::WeakRef<adw::ApplicationWindow>, action: WindowAction) {
    let Some(window) = window.upgrade() else {
        return;
    };
    match action {
        WindowAction::Minimize => window.minimize(),
        WindowAction::Maximize if window.is_maximized() => window.unmaximize(),
        WindowAction::Maximize => window.maximize(),
        WindowAction::Close => window.close(),
    }
}

/// Removes the trailing divider and window controls from a kit header bar when the unified top
/// tab strip owns the window controls above it.
fn strip_window_controls(header: &gtk::Widget) {
    let Some(bar) = header.downcast_ref::<gtk::Box>() else {
        return;
    };
    for class in ["alder-wcs", "alder-rule"] {
        if let Some(child) = bar.last_child().filter(|w| w.has_css_class(class)) {
            bar.remove(&child);
        }
    }
}

fn caption(view: &BrowserView) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("files-caption");
    let title = gtk::Label::new(Some(&format!("In {}", view.title.as_str()).to_uppercase()));
    title.add_css_class("files-heading");
    title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    title.set_xalign(0.0);
    title.set_hexpand(true);
    row.append(&title);
    let field = match view.sort.field {
        model::SortField::Name => "Name",
        model::SortField::Modified => "Modified",
        model::SortField::Size => "Size",
        model::SortField::Type => "Type",
    };
    // The Home drawing uses a downward arrow for A–Z; Modified uses it for newest first.
    let down = if view.sort.field == model::SortField::Modified {
        view.sort.descending
    } else {
        !view.sort.descending
    };
    let direction = if down { "↓" } else { "↑" };
    let group = if view.sort.folders_first {
        " · folders first"
    } else {
        ""
    };
    let words = view.grove_notes.as_ref().map_or_else(
        || format!("{field} {direction}{group}"),
        |notes| format!("{field} {direction} · {}", notes.hidden.as_str()),
    );
    let sort = gtk::Label::new(Some(&words));
    sort.add_css_class("files-sort");
    row.append(&sort);
    row
}

/// The reason, as the tooltip of every disabled button under `widget`.
fn explain_disabled(widget: &gtk::Widget, reason: &str) {
    let mut next = widget.first_child();
    while let Some(child) = next {
        if let Some(button) = child.downcast_ref::<gtk::Button>()
            && !button.is_sensitive()
        {
            button.set_tooltip_text(Some(reason));
        }
        explain_disabled(&child, reason);
        next = child.next_sibling();
    }
}

fn footer(view: &BrowserView) -> (gtk::Box, gtk::Label) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("files-foot");
    let summary = gtk::Label::new(view.status_line().as_deref());
    summary.set_xalign(0.0);
    summary.set_hexpand(true);
    row.append(&summary);
    let selection = gtk::Label::new(view.selection.as_ref().map(ToString::to_string).as_deref());
    selection.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    row.append(&selection);
    (row, selection)
}

impl Browser {
    pub fn new(
        window: glib::WeakRef<adw::ApplicationWindow>,
        state: State,
        source: Source,
        icons: crate::style::Icons,
        host: Rc<Host>,
    ) -> Rc<Self> {
        let catalogue = match &source {
            #[cfg(feature = "fixture")]
            Source::Sample { .. } => model::fixtures::catalogue().unwrap_or_default(),
            Source::Live(_) => alder_apps::open::Snapshot::default(),
        };
        let browser = Rc::new(Self {
            host: host.clone(),
            jobs_ui: Ui::new(),
            status: RefCell::default(),
            trash: RefCell::default(),
            shown: Rc::default(),
            layout_seq: Cell::default(),
            narrow_nav: RefCell::default(),
            narrow_foot: RefCell::default(),
            catalogue: RefCell::new(Arc::new(catalogue)),
            pending: RefCell::default(),
            reads_in_flight: Cell::default(),
            queued: RefCell::default(),
            window,
            state: RefCell::new(state),
            source,
            grove_watch: Cell::default(),
            groves_seq: Cell::default(),
            bookmark_watch: RefCell::default(),
            bookmark_ticket: Cell::default(),
            icons,
            viewport: RefCell::default(),
        });
        host.register(Rc::downgrade(&browser));
        browser
    }

    pub fn live(
        window: &adw::ApplicationWindow,
        home: Path,
        icons: crate::style::Icons,
        host: Rc<Host>,
    ) -> Rc<Self> {
        let live = Live::new(home);
        let state = model::step(State::default(), Event::PlacesChanged(live.places())).0;
        let state = model::step(state, Event::DevicesListed(host.devices())).0;
        let browser = Self::new(window.downgrade(), state, Source::Live(live), icons, host);
        let weak = Rc::downgrade(&browser);
        // Replacing the listing widgets is not the same as closing the window:
        // a successful Start can itself trigger a service-driven redraw.
        window.connect_unmap(move |_| {
            if let Some(this) = weak.upgrade() {
                this.cancel_handoff();
            }
        });
        let home = browser.source.live().map(|l| l.home.clone());
        if let Some(home) = home {
            let weak = Rc::downgrade(&browser);
            let refresh_home = home.clone();
            let refresh = Rc::new(move || {
                let Some(this) = weak.upgrade() else { return };
                let seq = this.groves_seq.get().wrapping_add(1);
                this.groves_seq.set(seq);
                let weak = Rc::downgrade(&this);
                let home = refresh_home.clone();
                alder_ui::tasks::spawn_local(async move {
                    let result = alder_ui::tasks::spawn_blocking(move || {
                        crate::live::groves_snapshot(&home)
                    })
                    .await;
                    let Some(this) = weak.upgrade() else { return };
                    if this.groves_seq.get() != seq {
                        return;
                    }
                    let groves = match result {
                        Ok(Ok(groves)) => groves,
                        Ok(Err(error)) => {
                            tracing::warn!(%error, "cannot update Groves");
                            None
                        }
                        Err(_) => {
                            tracing::warn!("Groves lookup was interrupted");
                            None
                        }
                    };
                    this.apply_groves(groves);
                });
            });
            // Subscribe before the initial read so no daemon signal or bus appearance is missed.
            let notify = Rc::clone(&refresh);
            let guard = crate::live::watch_groves(&home, move || notify());
            browser.grove_watch.set(guard);
            refresh();
        }
        browser.follow_bookmarks();
        let weak = Rc::downgrade(&browser);
        alder_ui::tasks::spawn_local(async move {
            let settings = alder_ui::tasks::spawn_blocking(crate::projects::preferences).await;
            if let Some(this) = weak.upgrade()
                && let Some(live) = this.source.live()
            {
                match settings {
                    Ok(settings) => live.projects.borrow_mut().configure(settings),
                    Err(_) => tracing::warn!("cannot read Files preferences"),
                }
            }
        });
        let weak = Rc::downgrade(&browser);
        glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
            let Some(browser) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if let Some((id, change)) = browser.source.live().and_then(Live::change) {
                browser.dispatch(Event::Changed(id, change));
            }
            let project = browser
                .source
                .live()
                .and_then(|live| live.projects.borrow_mut().poll(&live.home));
            if let Some(event) = project {
                browser.redraw(event, browser.anchor());
            }
            glib::ControlFlow::Continue
        });
        browser
    }

    pub fn open_folder(self: &Rc<Self>, path: Path) {
        self.dispatch(Event::NewTab(path));
    }

    fn apply_groves(self: &Rc<Self>, groves: Option<Vec<model::Grove>>) {
        // A later service announcement invalidates this catalogue request.
        let loading = Arc::new(alder_apps::open::Snapshot::default());
        self.catalogue.replace(loading.clone());
        if groves.as_ref().is_some_and(|rows| !rows.is_empty()) {
            let weak = Rc::downgrade(self);
            alder_ui::tasks::spawn_local(async move {
                let result = alder_ui::tasks::spawn_blocking(crate::grove::catalogue).await;
                let Some(this) = weak.upgrade() else { return };
                if !Arc::ptr_eq(&this.catalogue.borrow(), &loading) {
                    return;
                }
                let apps = match result {
                    Ok(Ok(apps)) => apps,
                    _ => {
                        tracing::warn!("cannot list grove handoffs");
                        Default::default()
                    }
                };
                this.catalogue.replace(Arc::new(apps));
                if this.state.borrow().current().is_some() {
                    this.update(this.anchor());
                }
            });
        }
        let before = self.state.borrow().clone();
        self.dispatch(Event::GrovesChanged(groves));
        let changed = *self.state.borrow() != before;
        if changed && let Some(live) = self.source.live() {
            live.projects.borrow_mut().refresh();
        }
        if self.state.borrow().current().is_some() {
            self.update(self.anchor());
        }
    }

    /// One tab per folder the door names, with its items selected and scrolled to. What the model
    /// refuses is reported by count and ignored.
    pub fn open_door(self: &Rc<Self>, door: alder_apps::door::FilesDoor) {
        let refused = model::show::plan(&door).refused;
        if refused > 0 {
            tracing::warn!(refused, "ignored locations Files cannot show");
        }
        self.dispatch(Event::Door(door));
    }

    /// Whether any folder is open: a door that named nothing usable leaves none.
    pub fn is_open(&self) -> bool {
        self.state.borrow().current().is_some()
    }

    fn view(&self) -> Result<Box<BrowserView>, String> {
        match model::view(&self.state.borrow()).map_err(|e| e.to_string())? {
            WindowView::Browser(v) => Ok(v),
            WindowView::Empty(_) => Err("no path in browser".into()),
        }
    }

    fn key_at(&self, pos: u32) -> Option<model::EntryKey> {
        self.state
            .borrow()
            .entries()
            .get(usize::try_from(pos).ok()?)
            .map(model::Item::key)
    }

    fn dispatch(self: &Rc<Self>, event: Event) {
        // Going anywhere else leaves the Trash page; a listing or a watch does not.
        let leaving = matches!(
            event,
            Event::GoTo(_)
                | Event::Back
                | Event::Forward
                | Event::Up
                | Event::NewTab(_)
                | Event::Door(_)
                | Event::FocusTab(_)
                | Event::DeviceClicked(_)
        ) && self.trash.take().is_some();
        let mut state = self.state.take();
        if matches!(
            event,
            Event::NewTab(_) | Event::Door(_) | Event::FocusTab(_)
        ) || matches!(event, Event::Listed(id, _) if state.awaiting(id))
        {
            let anchor = self.anchor().and_then(|a| a.remember(&state));
            state = model::step(state, Event::Scrolled(anchor)).0;
        }
        let previous = state.current().cloned();
        let active = state.active_tab();
        let (next, cmd) = model::step(state, event);
        let stale = self
            .pending
            .borrow_mut()
            .as_mut()
            .and_then(|p| p.doors.as_mut())
            .is_some_and(|doors| !doors.follow_start(&next));
        if stale || matches!(cmd, Command::List(..) | Command::CloseWindow) {
            self.cancel_handoff();
        }
        let switched = active != next.active_tab();
        self.state.replace(next);
        let notice = self.state.borrow_mut().take_notice();
        match cmd {
            Command::Mount(id) => {
                if leaving {
                    self.update(None);
                }
                self.mount(id);
            }
            Command::None if leaving => self.update(None),
            Command::None => (),
            Command::Redraw => self.update(self.anchor()),
            Command::CloseWindow => {
                self.queued.take();
                if let Some(live) = self.source.live() {
                    live.stop();
                }
                if let Some(window) = self.window.upgrade() {
                    window.close();
                }
            }
            Command::Open(path, stamp) => {
                let Some(live) = self.source.live() else {
                    self.toast("Sample files cannot be opened.", Tone::Neutral);
                    return;
                };
                let token = alder_ui::activation_token();
                self.handoff(None, |cancelled| live.open(path, stamp, token, cancelled));
            }
            Command::List(id, path) => match &self.source {
                #[cfg(feature = "fixture")]
                Source::Sample { tree, .. } => {
                    let result = model::fixtures::listing(tree, &path);
                    self.dispatch(Event::Listed(id, result));
                    let anchor = Anchor::resume(&self.state.borrow());
                    self.update(anchor);
                }
                Source::Live(live) => {
                    let refresh = !switched && previous.as_ref() == Some(&path);
                    // GIO may keep enumerating after cancellation. Allow one
                    // replacement to run while the old read drains, then
                    // coalesce further navigation to the newest location.
                    if self.reads_in_flight.get() < 2 {
                        self.track_read(id, live.read(path));
                    } else {
                        live.stop();
                        self.queued.replace(Some(Read { id, path }));
                    }
                    if !refresh {
                        self.update(None);
                    }
                }
            },
        }
        if let Some(notice) = notice {
            self.toast(&notice.text, notice.tone);
        }
    }

    /// What the Devices port announced, one event at a time.
    pub fn device_events(self: &Rc<Self>, events: &[DeviceEvent]) {
        if self.source.live().is_some() {
            for event in events {
                self.dispatch(Event::Device(event.clone()));
            }
        }
    }

    /// Mounting runs a nested main loop, so it starts once this event has been handled.
    fn mount(self: &Rc<Self>, id: DeviceId) {
        if self.source.live().is_none() {
            self.toast("Sample drives cannot be opened.", Tone::Neutral);
            return;
        }
        let weak = Rc::downgrade(self);
        let host = self.host.clone();
        glib::idle_add_local_once(move || {
            let result = host.mount(id);
            host.deliver_devices();
            if let (Err(error), Some(this)) = (result, weak.upgrade()) {
                this.dispatch(Event::MountFailed(id, error));
            }
        });
    }

    fn eject(self: &Rc<Self>, id: DeviceId) {
        if self.source.live().is_none() {
            self.toast("Sample drives cannot be ejected.", Tone::Neutral);
            return;
        }
        let Some(device) = self.host.devices().into_iter().find(|d| d.id == id) else {
            return;
        };
        let DeviceState::Mounted { mount, .. } = &device.state else {
            return;
        };
        // Refused while a job writes to it; nothing is cancelled for the person.
        let writing = self.host.jobs().writing_below(mount);
        if let Some((_, job)) = writing {
            let show = alder_view::ActionId::new(SHOW_JOB)
                .ok()
                .zip(alder_view::Label::new("Show the job").ok())
                .map(|(id, label)| alder_view::Action::new(id, Text::new("Show"), label));
            self.show_toast(&Toast {
                text: Text::new(format!("{} is in use: {job}", device.label)),
                tone: Tone::Warn,
                undo: show,
            });
            return;
        }
        let weak = Rc::downgrade(self);
        let host = self.host.clone();
        glib::idle_add_local_once(move || {
            let result = host.eject(id);
            // Before the answer, so that "can be removed" is the last thing said.
            host.deliver_devices();
            let Some(this) = weak.upgrade() else { return };
            match result {
                Ok(()) => this.dispatch(Event::Ejected(device.label.clone())),
                Err(FsError::DeviceBusy(_)) => this.toast(
                    &format!(
                        "{} is busy, so it was not ejected. Try again in a moment.",
                        device.label
                    ),
                    Tone::Warn,
                ),
                Err(error) => this.toast(
                    &format!("Cannot eject {}: {error}.", device.label),
                    Tone::Danger,
                ),
            }
        });
    }

    fn track_read(
        self: &Rc<Self>,
        id: model::RequestId,
        reading: alder_ui::tasks::BlockingTask<Reply>,
    ) {
        self.reads_in_flight.update(|n| n.saturating_add(1));
        let weak = Rc::downgrade(self);
        alder_ui::tasks::spawn_local(async move {
            let result = reading.await;
            let Some(this) = weak.upgrade() else { return };
            this.reads_in_flight.update(|n| n.saturating_sub(1));
            let next = this.queued.take();
            if let Some(next) = next {
                let awaiting = this.state.borrow().awaiting(next.id);
                if awaiting && let Some(live) = this.source.live() {
                    drop(result);
                    this.track_read(next.id, live.read(next.path));
                    return;
                }
            }
            if this.state.borrow().awaiting(id) {
                this.complete(id, result);
            }
        });
    }

    fn complete(self: &Rc<Self>, id: model::RequestId, result: std::thread::Result<Reply>) {
        let (Some(live), Ok(reply)) = (self.source.live(), result) else {
            self.redraw(Event::Listed(id, Err(FsError::Io)), None);
            return;
        };
        let mut warning = None;
        match reply.volumes {
            Ok(volumes) => self.dispatch(Event::VolumesChanged(volumes)),
            Err(error) => warning = Some(format!("Could not update Devices: {error}")),
        }
        if reply.listing.is_ok() {
            live.projects
                .borrow_mut()
                .listing(self.state.borrow().current().map(|path| (id, path.clone())));
            match reply.watch {
                Ok(watch) => live.listen(id, watch),
                Err(error) => warning = Some(format!("Automatic updates unavailable: {error}")),
            }
        }
        self.dispatch(Event::Listed(id, reply.listing));
        let anchor = Anchor::resume(&self.state.borrow());
        self.update(anchor);
        if let Some(reason) = warning {
            self.toast(&reason, Tone::Warn);
        }
    }

    fn cancel_handoff(&self) {
        if let Some(pending) = self.pending.borrow().as_ref() {
            pending.cancelled.store(true, Ordering::Release);
        }
    }

    fn handoff(
        self: &Rc<Self>,
        doors: Option<model::doors::Doors>,
        start: impl FnOnce(Arc<AtomicBool>) -> alder_ui::tasks::BlockingTask<Result<(), String>>,
    ) {
        if self.pending.borrow().is_some() {
            self.toast("Another action is still finishing.", Tone::Neutral);
            return;
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        self.pending.replace(Some(Handoff {
            doors,
            cancelled: cancelled.clone(),
        }));
        let opening = start(cancelled.clone());
        let weak = Rc::downgrade(self);
        alder_ui::tasks::spawn_local(async move {
            let result = opening
                .await
                .unwrap_or_else(|_| Err("Could not start the application.".into()));
            let Some(this) = weak.upgrade() else { return };
            this.pending.take();
            if !cancelled.load(Ordering::Acquire)
                && let Err(reason) = result
            {
                this.toast(&reason, Tone::Danger);
            }
        });
    }

    fn door_handler(
        self: &Rc<Self>,
        source: glib::WeakRef<gtk::Box>,
        doors: model::doors::Doors,
    ) -> impl Fn(model::doors::Pick) + 'static {
        let this = self.clone();
        let shown = self.catalogue.borrow().clone();
        move |pick| {
            if source.upgrade().is_none_or(|w| !w.is_mapped())
                || !doors.current(&this.state.borrow())
            {
                return;
            }
            let choice = |cancelled| crate::grove::Choice {
                doors: doors.clone(),
                pick,
                shown: shown.clone(),
                cancelled,
            };
            match &this.source {
                #[cfg(feature = "fixture")]
                Source::Sample {
                    tree,
                    service,
                    launcher,
                } => {
                    let choice = choice(Arc::default());
                    let result =
                        choice.run(tree.as_ref(), service, || Ok((*shown).clone()), launcher);
                    let places = model::fixtures::sample_places(service).unwrap_or_else(|e| {
                        tracing::warn!(%e, "cannot refresh sample groves");
                        None
                    });
                    this.redraw(Event::GrovesChanged(places), this.anchor());
                    match result {
                        Ok(()) if matches!(choice.pick, model::doors::Pick::Open(_)) => this.toast(
                            "Sample action recorded. No application was opened.",
                            Tone::Neutral,
                        ),
                        Ok(()) => (),
                        Err(reason) => this.toast(&reason, Tone::Danger),
                    }
                }
                Source::Live(live) => {
                    let home = live.home.clone();
                    let token = alder_ui::activation_token();
                    this.handoff(Some(doors.clone()), |cancelled| {
                        let choice = choice(cancelled);
                        alder_ui::tasks::start_blocking(move || choice.live(&home, token))
                    });
                }
            }
        }
    }

    fn folder_menu(
        self: &Rc<Self>,
        content: &gtk::Box,
        selection: &gtk::SingleSelection,
    ) -> crate::grove_row::FolderMenu {
        let this = self.clone();
        let source = content.downgrade();
        let selection = selection.downgrade();
        Rc::new(move |anchor, key| {
            if !anchor.is_mapped() || source.upgrade().is_none_or(|w| !w.is_mapped()) {
                return;
            }
            let Some(selection) = selection.upgrade() else {
                return;
            };
            let Some(pos) = this
                .state
                .borrow()
                .position(key)
                .and_then(|pos| u32::try_from(pos).ok())
            else {
                return;
            };
            let Some(doors) = this.state.borrow().doors(Some(key)) else {
                return;
            };
            let Ok(offers) = doors.open_in(&this.catalogue.borrow()) else {
                return;
            };
            selection.set_selected(pos);
            let pick = this.door_handler(source.clone(), doors.clone());
            let open = this.clone();
            let key = key.clone();
            let parent = source.clone();
            crate::grove_row::popup(
                anchor,
                &offers,
                move || {
                    if parent.upgrade().is_some_and(|w| w.is_mapped())
                        && doors.current(&open.state.borrow())
                    {
                        open.dispatch(Event::Activate(key.clone()));
                    }
                },
                pick,
            );
        })
    }

    fn anchor(&self) -> Option<Anchor> {
        self.viewport
            .borrow()
            .as_ref()
            .and_then(|v| v.rows.anchor(&v.adjustment.upgrade()?, v.prior))
    }

    fn toast(self: &Rc<Self>, text: &str, tone: Tone) {
        self.show_toast(&Toast {
            text: Text::new(text),
            tone,
            undo: None,
        });
    }

    fn show_toast(self: &Rc<Self>, message: &Toast) {
        let Some(overlay) = self
            .window
            .upgrade()
            .and_then(|w| w.content())
            .and_downcast::<gtk::Overlay>()
        else {
            return;
        };
        if let Some(old) = overlay
            .last_child()
            .filter(|w| w.has_css_class("files-toast"))
        {
            overlay.remove_overlay(&old);
        }
        let this = self.clone();
        self.shown.replace(Some(message.clone()));
        let (shown, mine) = (self.shown.clone(), message.clone());
        let toast = widgets::toast(
            message,
            move |action| {
                if action.as_str() == SHOW_JOB {
                    this.jobs_ui.popup();
                } else {
                    this.undo();
                }
            },
            move || {
                if shown.borrow().as_ref() == Some(&mine) {
                    shown.take();
                }
            },
        );
        toast.add_css_class("files-toast");
        toast.set_halign(gtk::Align::Center);
        toast.set_valign(gtk::Align::End);
        overlay.add_overlay(&toast);
    }

    fn sidebar(self: &Rc<Self>, controls: &Rc<Controls>) -> gtk::Widget {
        let side = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let this = self.clone();
        let actions = controls.clone();
        let menu = self.clone();
        let (ejector, ejects) = (self.clone(), controls.clone());
        let places = widgets::sidebar_with_menu(
            &controls.places,
            move |id| {
                if let Some(event) = actions.place(id) {
                    this.dispatch(event);
                }
            },
            move |action| {
                if let Some(id) = ejects.eject(action) {
                    ejector.eject(id);
                }
            },
            move |id, anchor| menu.bookmark_menu(id, anchor),
        );
        let scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .propagate_natural_width(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&places)
            .build();
        side.append(&scroll);
        let this = self.clone();
        side.append(&widgets::sidebar(
            &controls.foot,
            move |id| {
                if Controls::is_trash(id) && !this.in_trash() {
                    this.open_trash();
                }
            },
            |_| {},
        ));
        side.upcast()
    }

    fn command(&self, controls: &Controls, name: &str) -> Option<Event> {
        let Ok(id) = CommandId::new(name) else {
            tracing::error!(name, "invalid header action");
            return None;
        };
        controls.event(&self.state.borrow(), &id)
    }

    fn redraw(self: &Rc<Self>, event: Event, anchor: Option<Anchor>) {
        self.dispatch(event);
        self.update(anchor);
    }

    fn update(self: &Rc<Self>, anchor: Option<Anchor>) {
        if let Some(window) = self.window.upgrade()
            && let Err(reason) = self.render(&window, anchor)
        {
            tracing::error!(%reason, "cannot update listing");
        }
    }

    fn header(self: &Rc<Self>, controls: &Rc<Controls>) -> gtk::Widget {
        let this = self.clone();
        let toolbar = controls.clone();
        let crumbs = controls.clone();
        let navigate = self.clone();
        let window = self.window.clone();
        let bar = widgets::header(
            &controls.header,
            move |id| {
                if let Some(event) = this.command(&toolbar, id.as_str()) {
                    if matches!(event, Event::ViewChanged(_)) {
                        this.redraw(event, this.anchor());
                    } else {
                        this.dispatch(event);
                    }
                }
            },
            move |index| {
                // The only crumb of the Trash page is the page itself.
                if navigate.in_trash() {
                    return;
                }
                if let Some(event) = crumbs.crumb(index) {
                    navigate.dispatch(event);
                }
            },
            move |action| {
                perform_window_action(&window, action);
            },
        );
        // The ring lives as long as the window, not as long as one rendering of it, so a job's
        // popover and a question in it survive the listing being redrawn under it.
        let ring = self.jobs_ui.widget();
        let was_open = self.jobs_ui.is_open();
        if ring.parent().is_some() {
            ring.unparent();
        }
        if let Some(path) = std::iter::successors(bar.first_child(), |w| w.next_sibling())
            .find(|w| w.has_css_class("alder-pathbar"))
            .and_then(|w| w.parent().map(|_| w))
            && let Some(bar) = bar.downcast_ref::<gtk::Box>()
        {
            bar.insert_child_after(ring, Some(&path));
        }
        if was_open {
            ring.popup();
        }
        bar
    }

    /// Top window chrome: a single nav/pathbar header for one tab, or a unified tab strip with
    /// window controls merged above a slim nav bar when multiple tabs are open.
    fn chrome(
        self: &Rc<Self>,
        view: &BrowserView,
        controls: &Rc<Controls>,
        content: &gtk::Box,
    ) -> Result<gtk::Widget, String> {
        let nav = self.header(controls);
        if let Some(chip) = &view.grove {
            show_grove_chip(&nav, chip);
        }
        if view.tabs.len() <= 1 {
            return Ok(nav);
        }
        strip_window_controls(&nav);
        nav.add_css_class("files-nav");
        let this = self.clone();
        let new_tab = self
            .command(controls, "tab.new")
            .ok_or("missing new tab action")?;
        let source = content.downgrade();
        let tabs = crate::tabs::strip(view, new_tab, move |event| {
            if source.upgrade().is_some_and(|w| w.is_mapped()) {
                this.dispatch(event);
            }
        })?;
        let tabbar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tabbar.add_css_class("files-tabbar");
        tabbar.append(&tabs);
        let window = self.window.clone();
        let buttons = widgets::window_buttons(move |action| {
            perform_window_action(&window, action);
        });
        buttons.set_valign(gtk::Align::Center);
        tabbar.append(&buttons);
        let handle = gtk::WindowHandle::new();
        handle.set_child(Some(&tabbar));
        let stack = gtk::Box::new(gtk::Orientation::Vertical, 0);
        stack.add_css_class("files-chrome");
        stack.append(&handle);
        stack.append(&nav);
        Ok(stack.upcast())
    }

    /// Drag and drop inside this window: a drop is a copy or a move request like any other.
    fn dnd_hooks(self: &Rc<Self>) -> crate::dnd::Hooks {
        let (drag, drop) = (Rc::downgrade(self), Rc::downgrade(self));
        crate::dnd::Hooks {
            dragged: Rc::new(move |key| {
                let Some(this) = drag.upgrade() else {
                    return Vec::new();
                };
                let state = this.state.borrow();
                let Some(here) = state.current() else {
                    return Vec::new();
                };
                if state.selection().contains(key) {
                    state
                        .selection()
                        .iter()
                        .map(|k| here.join(&k.name))
                        .collect()
                } else {
                    vec![here.join(&key.name)]
                }
            }),
            dropped: Rc::new(move |sources, onto, copy| {
                let Some(this) = drop.upgrade() else { return };
                let Some(destination) = this
                    .state
                    .borrow()
                    .current()
                    .map(|here| here.join(&onto.name))
                else {
                    return;
                };
                // Dropped where they already are: nothing to do.
                if sources
                    .iter()
                    .all(|s| s.parent().as_ref() == Some(&destination))
                {
                    return;
                }
                let op = if copy {
                    alder_fileops::job::JobOp::Copy
                } else {
                    alder_fileops::job::JobOp::Move
                };
                this.start(&alder_fileops::job::Request {
                    op,
                    sources,
                    destination,
                });
            }),
        }
    }

    /// The ring and the popover, from what the model says now.
    pub fn sync_jobs(self: &Rc<Self>) {
        let Ok(view) = self.host.view() else { return };
        let weak = Rc::downgrade(self);
        let act: Rc<dyn Fn(Act)> = Rc::new(move |act| {
            if let Some(this) = weak.upgrade() {
                this.act(act);
            }
        });
        let label = self.status.borrow().clone();
        if let Some(label) = label {
            label.set_label(view.status.as_ref().map_or("", Text::as_str));
        }
        self.jobs_ui.sync(&view, &act);
        self.sync_narrow_footer();
    }

    fn act(self: &Rc<Self>, act: Act) {
        match act {
            Act::Answer(id, question, pressed, rest) => {
                if !self.host.jobs().answer(id, &question, &pressed, rest) {
                    tracing::warn!("a conflict answer was refused");
                }
            }
            Act::Control(id, message) => {
                tracing::info!(?message, "job control from the popover");
                self.host.jobs().control(id, message);
            }
            Act::Undo => self.undo(),
            Act::Dismiss(id) => self.host.jobs().dismiss(id),
        }
        self.sync_jobs();
    }

    /// Called by the host's timer, on the main thread.
    pub fn jobs_changed(self: &Rc<Self>, settled: &[Settled]) {
        let mut refresh = false;
        for s in settled {
            refresh |= s.touched;
            if let Some(reason) = &s.failure {
                self.toast(reason, Tone::Danger);
            } else if s.undoable {
                let toast = self.host.jobs().toast();
                if let Ok(Some(toast)) = toast {
                    self.show_toast(&toast);
                }
            }
            if let Some(ask) = s.ask.clone() {
                self.ask_delete(ask);
            }
        }
        // Not `if let` on the borrow: dispatch takes the state.
        let here = self.state.borrow().current().cloned();
        if refresh && let Some(here) = here {
            self.dispatch(Event::GoTo(here));
        }
        self.sync_jobs();
    }

    fn undo(self: &Rc<Self>) {
        let mut fs = alder_fileops_gio::GioFs::new();
        match self.host.undo(&mut fs) {
            Ok(n) => self.toast(
                &if n == 1 {
                    "Put 1 item back".to_owned()
                } else {
                    format!("Put {n} items back")
                },
                Tone::Neutral,
            ),
            Err(reason) => self.toast(
                &format!("Cannot undo, so nothing was changed: {reason}."),
                Tone::Warn,
            ),
        }
        if self.in_trash() {
            self.reload_trash(|_| ());
        } else {
            let here = self.state.borrow().current().cloned();
            if let Some(here) = here {
                self.dispatch(Event::GoTo(here));
            }
        }
        self.sync_jobs();
    }

    /// A file operation asked by a key, the menu or a drop.
    pub fn file_op(self: &Rc<Self>, intent: Intent) {
        let Some(here) = self.state.borrow().current().cloned() else {
            return;
        };
        let next = self.host.jobs().intent(intent, &here);
        match next {
            Next::Nothing => (),
            Next::Start(request) => self.start(&request),
            Next::Ask(ask) => self.ask_delete(ask),
            Next::Name(path) => self.ask_name(path, None, None),
            Next::Make(make) => self.make(make),
        }
    }

    /// The folder's own context menu: a secondary click on its background, not on an item.
    fn background_menu(self: &Rc<Self>, content: &gtk::Box, enabled: bool) {
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_SECONDARY);
        let (this, area) = (self.clone(), content.downgrade());
        click.connect_pressed(move |_, _, x, y| {
            let Some(area) = area.upgrade() else { return };
            // Over an item the click belongs to the item.
            let mut picked = area.pick(x, y, gtk::PickFlags::DEFAULT);
            while let Some(widget) = picked {
                if matches!(widget.css_name().as_str(), "row" | "child") {
                    return;
                }
                picked = widget.parent();
            }
            let popover = gtk::Popover::new();
            popover.set_parent(&area);
            popover.set_has_arrow(false);
            popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
            let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
            for make in [Make::Folder, Make::Document] {
                let item = gtk::Button::with_label(make.title());
                item.set_has_frame(false);
                item.set_sensitive(enabled);
                let (this, popover) = (this.clone(), popover.clone());
                item.connect_clicked(move |_| {
                    popover.popdown();
                    this.file_op(Intent::New(make));
                });
                column.append(&item);
            }
            let marked = this.bookmarked_here();
            let item = gtk::Button::with_label(if marked {
                "Remove from Bookmarks"
            } else {
                "Add to Bookmarks"
            });
            item.set_has_frame(false);
            let (open, shut) = (this.clone(), popover.clone());
            item.connect_clicked(move |_| {
                shut.popdown();
                open.toggle_bookmark();
            });
            column.append(&item);
            popover.set_child(Some(&column));
            popover.connect_closed(|p| p.unparent());
            popover.popup();
        });
        content.add_controller(click);
    }

    /// New folder or New document, here: made at once under a proposed name, then the name is
    /// asked as F2 asks it. A refusal for want of permission is remembered, so the commands are
    /// disabled here from then on, with the reason.
    fn make(self: &Rc<Self>, make: Make) {
        let Some(here) = self.state.borrow().current().cloned() else {
            return;
        };
        if !self.state.borrow().can_make_here() {
            return;
        }
        if !matches!(self.source, Source::Live(_)) {
            self.toast("Sample files cannot be changed.", Tone::Neutral);
            return;
        }
        let result = {
            let mut fs = alder_fileops_gio::GioFs::new();
            self.host.jobs().create(&mut fs, &here, make)
        };
        match result {
            Ok(created) => {
                self.show_toast(&created.toast);
                self.dispatch(Event::GoTo(here));
                self.sync_jobs();
                self.ask_name(created.path, None, Some(make));
            }
            Err(error) => {
                if matches!(error, FsError::PermissionDenied(_)) {
                    self.redraw(Event::WriteRefused(here), self.anchor());
                }
                self.toast(
                    &alder_files_model::jobs::failure_words(make, &error),
                    Tone::Danger,
                );
            }
        }
    }

    fn start(self: &Rc<Self>, request: &alder_fileops::job::Request) {
        match self.host.start(request) {
            Ok(()) => self.sync_jobs(),
            Err(reason) => self.toast(&reason, Tone::Danger),
        }
    }

    fn dialog(self: &Rc<Self>, title: &str, child: &gtk::Widget) -> Option<adw::Dialog> {
        let window = self.window.upgrade()?;
        let dialog = adw::Dialog::builder().title(title).child(child).build();
        dialog.present(Some(&window));
        Some(dialog)
    }

    /// "This cannot be undone": the only way a permanent delete starts.
    fn ask_delete(self: &Rc<Self>, ask: DeleteAsk) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Ok(view) = ask.view() else { return };
        let slot = Rc::new(RefCell::new(Some(ask)));
        let this = self.clone();
        alder_ui::dialogs::present_confirm(&window, &view, move |pressed| {
            let ask = slot.borrow_mut().take();
            if let Some(ask) = ask
                && let Some(request) = ask.answer(pressed)
            {
                this.start(&request);
            }
        });
    }

    /// F2: a field with the name, the stem selected. A refusal comes back in words, and the
    /// field stays.
    fn ask_name(self: &Rc<Self>, path: Path, refusal: Option<String>, made: Option<Make>) {
        let Some(old) = path.name().map(ToString::to_string) else {
            return;
        };
        let own = path.name().cloned();
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        body.add_css_class("alder-db");
        let entry = gtk::Entry::new();
        entry.set_text(&old);
        let stem = old.rfind('.').filter(|i| *i > 0).unwrap_or(old.len());
        entry.select_region(0, i32::try_from(old[..stem].chars().count()).unwrap_or(-1));
        body.append(&entry);
        // One sentence under the field, kept up to date as the name is typed; while it says
        // something, Enter and the button do nothing.
        let note = gtk::Label::new(refusal.as_deref());
        note.add_css_class("alder-pdetail");
        note.set_xalign(0.0);
        note.set_wrap(true);
        note.set_visible(refusal.is_some());
        body.append(&note);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.add_css_class("alder-da");
        row.set_halign(gtk::Align::End);
        let shown: Rc<RefCell<Option<adw::Dialog>>> = Rc::default();
        let (this, closer, typed, target) = (self.clone(), shown.clone(), entry.clone(), path);
        let finish: Rc<dyn Fn(&alder_view::ActionId)> = Rc::new(move |pressed| {
            let dialog = closer.borrow_mut().take();
            if let Some(dialog) = dialog {
                dialog.force_close();
            }
            if pressed.as_str() != "rename-ok" {
                return;
            }
            // Keeping the proposed name of something just made is a rename to itself: nothing.
            let result = {
                let mut fs = alder_fileops_gio::GioFs::new();
                this.host.jobs().rename(&mut fs, &target, &typed.text())
            };
            match result {
                Ok(()) => {
                    let toast = this.host.jobs().toast();
                    if let Ok(Some(toast)) = toast {
                        this.show_toast(&toast);
                    }
                    let here = this.state.borrow().current().cloned();
                    if let Some(here) = here {
                        this.dispatch(Event::GoTo(here));
                    }
                    this.sync_jobs();
                }
                Err(why) => this.ask_name(target.clone(), Some(why.to_string()), made),
            }
        });
        let ok = finish.clone();
        let (state, field_note) = (self.clone(), note.clone());
        let refused = move |typed: &str| {
            state
                .state
                .borrow()
                .name_refusal(typed, own.as_ref())
                .map(|why| why.to_string())
        };
        let refused = Rc::new(refused);
        let check = refused.clone();
        entry.connect_activate(move |entry| {
            if check(&entry.text()).is_some() {
                return;
            }
            if let Ok(id) = alder_view::ActionId::new("rename-ok") {
                ok(&id);
            }
        });
        let confirm: Rc<RefCell<Option<gtk::Button>>> = Rc::default();
        let (live, button) = (refused.clone(), confirm.clone());
        entry.connect_changed(move |entry| {
            let why = live(&entry.text());
            field_note.set_label(why.as_deref().unwrap_or(""));
            field_note.set_visible(why.is_some());
            let button = button.borrow().clone();
            if let Some(button) = button {
                button.set_sensitive(why.is_none());
            }
        });
        for (id, text, label, emphasis) in [
            (
                "rename-cancel",
                "Cancel",
                "Cancel the rename",
                alder_view::Emphasis::Plain,
            ),
            (
                "rename-ok",
                "Rename",
                "Rename",
                alder_view::Emphasis::Primary,
            ),
        ] {
            let (Ok(id), Ok(label)) =
                (alder_view::ActionId::new(id), alder_view::Label::new(label))
            else {
                continue;
            };
            let mut action = alder_view::Action::new(id, Text::new(text), label);
            action.emphasis = emphasis;
            let button = widgets::button(&action, false, &finish);
            if action.id.as_str() == "rename-ok" {
                confirm.replace(Some(button.clone()));
            }
            row.append(&button);
        }
        body.append(&row);
        let title = match made {
            Some(make) => format!(
                "Name your new {}",
                if make == Make::Folder {
                    "folder"
                } else {
                    "document"
                }
            ),
            None => format!("Rename “{old}”"),
        };
        *shown.borrow_mut() = self.dialog(&title, body.upcast_ref());
        entry.grab_focus();
    }

    pub fn render(
        self: &Rc<Self>,
        window: &adw::ApplicationWindow,
        anchor: Option<Anchor>,
    ) -> Result<(), String> {
        let view = self.view()?;
        let controls = Controls::new(&self.state.borrow(), &view).map_err(|e| e.to_string())?;
        let is_narrow = self.state.borrow().layout().is_narrow();
        if self.in_trash() {
            let controls = Rc::new(controls.showing_trash().map_err(|e| e.to_string())?);
            if is_narrow {
                return self.render_narrow_trash(window, &controls);
            }
            self.narrow_nav.take();
            self.narrow_foot.take();
            return self.render_trash(window, &controls);
        }
        let controls = Rc::new(controls);
        if is_narrow {
            return self.render_narrow(window, &view, &controls, anchor);
        }
        self.narrow_nav.take();
        self.narrow_foot.take();
        let selection = crate::listing::selection(&view.entries);
        let rows = Rows::new(view.presentation, selection.n_items());
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let menu = view
            .grove
            .as_ref()
            .map(|_| self.folder_menu(&content, &selection));
        let listing = match view.mode {
            model::ViewMode::Grid => Listing::Grid(crate::grid::grid(
                &selection,
                self.icons.grid,
                menu.clone(),
                Some(self.dnd_hooks()),
            )),
            model::ViewMode::List => {
                let this = self.clone();
                let actions = controls.clone();
                Listing::List(crate::list::list(
                    &selection,
                    view.sort,
                    view.project
                        .as_ref()
                        .is_some_and(|p| p.checkout.changes.is_some()),
                    self.icons.list,
                    menu.clone(),
                    Some(self.dnd_hooks()),
                    move |name| {
                        if let Some(event) = this.command(&actions, name) {
                            this.redraw(event, None);
                        }
                    },
                )?)
            }
        };
        listing
            .widget()
            .update_property(&[gtk::accessible::Property::Label("Folder contents")]);
        let (foot, summary) = footer(&view);
        // A running copy's count sits in the middle of the footer, as `15d` draws it.
        let jobs_status = gtk::Label::new(None);
        jobs_status.set_margin_start(crate::jobs::gap());
        jobs_status.set_margin_end(crate::jobs::gap());
        foot.insert_child_after(&jobs_status, Some(&summary));
        self.status.replace(Some(jobs_status));
        let select = self.clone();
        // A refresh replaces the whole listing. Never interpret an old GTK
        // position against the entries of a different snapshot.
        let source = listing.widget().downgrade();
        selection.connect_selected_notify(move |s| {
            if source.upgrade().is_none_or(|widget| !widget.is_mapped()) {
                return;
            }
            let keys = select.key_at(s.selected()).into_iter().collect();
            select.dispatch(Event::Select(keys));
            let message = select.state.borrow().selection_summary();
            summary.set_label(&message.map(|m| m.to_string()).unwrap_or_default());
        });
        let activate = self.clone();
        let open = move |widget: &gtk::Widget, pos| {
            if widget.is_mapped()
                && let Some(key) = activate.key_at(pos)
            {
                activate.dispatch(Event::Activate(key));
            }
        };
        match &listing {
            Listing::Grid(grid) => {
                grid.connect_activate(move |grid, pos| open(grid.upcast_ref(), pos))
            }
            Listing::List(list) => {
                list.connect_activate(move |list, pos| open(list.upcast_ref(), pos))
            }
            Listing::Narrow(list) => {
                list.connect_activate(move |list, pos| open(list.upcast_ref(), pos))
            }
        };
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        if let (Some(chip), Some(doors)) = (&view.grove, &view.grove_home) {
            let offers = doors
                .open_in(&self.catalogue.borrow())
                .map_err(|e| e.to_string())?;
            let pick = self.door_handler(content.downgrade(), doors.clone());
            content.append(&crate::grove_row::banner(
                chip,
                doors,
                view.grove_notes.as_ref(),
                &offers,
                pick,
            ));
        }
        if let Some(project) = &view.project {
            let this = self.clone();
            let folder = view.path.clone();
            let request = self.state.borrow().request();
            let shown = project.apps.clone();
            // A refresh may replace a project row without changing the path.
            let source = content.downgrade();
            let row =
                crate::project_row::row(view.title.as_str(), view.now, project, move |action| {
                    if source.upgrade().is_none_or(|widget| !widget.is_mapped())
                        || this.state.borrow().request() != request
                    {
                        return;
                    }
                    let Some(live) = this.source.live() else {
                        this.toast(
                            "Sample folders cannot be opened in another app.",
                            Tone::Neutral,
                        );
                        return;
                    };
                    let Some(app) = shown.get(action) else { return };
                    let token = alder_ui::activation_token();
                    this.handoff(None, |cancelled| {
                        crate::projects::handoff(
                            live.home.clone(),
                            folder.clone(),
                            token,
                            crate::projects::Choice {
                                action: action.clone(),
                                app: app.clone(),
                                cancelled,
                            },
                        )
                    });
                });
            content.append(&row);
        }
        if view.mode == model::ViewMode::Grid {
            content.append(&caption(&view));
        }
        let scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(if view.mode == model::ViewMode::Grid {
                gtk::PolicyType::Never
            } else {
                gtk::PolicyType::Automatic
            })
            .child(listing.widget())
            .build();
        match &view.load {
            model::Load::Failed(error) => {
                let failure = alder_view::EmptyState {
                    icon: alder_view::IconName::new("folder").map_err(|e| e.to_string())?,
                    title: Text::new("Cannot open this folder"),
                    body: Some(Text::new(error.to_string())),
                    actions: Vec::new(),
                };
                let reason = widgets::empty_state(&failure, |_| {});
                reason.set_vexpand(true);
                content.append(&reason);
            }
            model::Load::Loading(_) if view.entries.is_empty() => {
                let busy = gtk::Spinner::new();
                busy.set_vexpand(true);
                busy.set_valign(gtk::Align::Center);
                busy.start();
                content.append(&busy);
            }
            model::Load::IdExhausted => return Err("no listing request id available".into()),
            model::Load::Idle if view.empty.is_some() => {
                if let Some(empty) = &view.empty {
                    let this = self.clone();
                    let widget = widgets::empty_state(empty, move |id| {
                        if let Some(make) = Make::of_command(id.as_str()) {
                            this.file_op(Intent::New(make));
                        }
                    });
                    // A disabled command is still shown, and says why.
                    if let Some(reason) = &view.make_reason {
                        explain_disabled(&widget, reason.as_str());
                    }
                    widget.set_vexpand(true);
                    content.append(&widget);
                }
            }
            model::Load::Idle | model::Load::Loading(_) => {
                content.append(&scroll);
            }
        }
        self.background_menu(&content, view.make_reason.is_none());
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        content.append(&foot);
        let side = self.sidebar(&controls);
        let header = self.chrome(&view, &controls, &content)?;
        let frame = widgets::app_window(Some(&side), &header, content.upcast_ref());
        frame.add_css_class("files");
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let this = self.clone();
        let items = listing.clone();
        keys.connect_key_pressed(move |_, key, _, mods| {
            if let Some(menu) = &menu {
                if items
                    .widget()
                    .root()
                    .and_then(|r| r.focus())
                    .is_some_and(|w| w.ancestor(gtk::Popover::static_type()).is_some())
                {
                    return glib::Propagation::Proceed;
                }
                if (key == gdk::Key::Menu
                    || (key == gdk::Key::F10 && mods.contains(gdk::ModifierType::SHIFT_MASK)))
                    && items.focused()
                    && let Some(key) = this.key_at(selection.selected())
                {
                    let focus = items.widget().focus_child();
                    menu(focus.as_ref().unwrap_or(items.widget()), &key);
                    return glib::Propagation::Stop;
                }
            }
            let Some(chord) = chord(key, mods) else {
                return glib::Propagation::Proceed;
            };
            let Some(id) = controls.resolve(&chord, items.focused()) else {
                return glib::Propagation::Proceed;
            };
            let event = controls.event_in_columns(
                &this.state.borrow(),
                id,
                items.columns(this.icons.layout),
            );
            match event {
                Some(Event::Select(keys)) => {
                    let pos = keys
                        .first()
                        .and_then(|key| this.state.borrow().position(key));
                    if let Some(pos) = pos.and_then(|p| u32::try_from(p).ok()) {
                        selection.set_selected(pos);
                        items.focus_item(pos);
                    }
                }
                Some(event) => this.dispatch(event),
                None if id.as_str() == model::controls::BOOKMARK_TOGGLE => this.toggle_bookmark(),
                None => {
                    let intent = controls.intent(&this.state.borrow(), id);
                    if let Some(intent) = intent {
                        this.file_op(intent);
                    }
                }
            }
            glib::Propagation::Stop
        });
        frame.add_controller(keys);
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&frame));
        window.set_content(Some(&overlay));
        if listing.widget().root().is_some() {
            self.viewport.replace(Some(Viewport {
                rows,
                adjustment: scroll.vadjustment().downgrade(),
                prior: anchor,
            }));
            listing.widget().grab_focus();
            if let Some(anchor) = anchor {
                rows.restore(&scroll, anchor);
            }
        } else {
            // The spinner and the failure page have no focusable listing.
            // Keep tab shortcuts on the rooted frame in both states.
            self.viewport.take();
            frame.set_focusable(true);
            frame.grab_focus();
        }
        let shown = self.shown.borrow().clone();
        if let Some(message) = shown {
            self.show_toast(&message);
        }
        self.sync_jobs();
        if self.host.is_sample() {
            // The sample is the screen of `15d`: the popover is open, as drawn.
            self.jobs_ui.open_once();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focused_listing_completes_while_an_obsolete_read_is_held()
    -> Result<(), Box<dyn std::error::Error>> {
        use alder_fileops::{Change, Subscription};
        use std::{sync::mpsc, time::Duration};

        let dir = tempfile::tempdir()?;
        std::fs::write(dir.path().join("current.txt"), b"current")?;
        let home = alder_fileops_gio::convert::path_of(dir.path()).ok_or("temporary folder")?;
        let old = Path::parse("/held")?;
        let (state, _) = model::step(State::default(), Event::NewTab(old.clone()));
        let first = state.request();
        let browser = Browser::new(
            glib::WeakRef::new(),
            state,
            Source::Live(Live::new(home.clone())),
            crate::style::Style::load()?.icons,
            Host::new(&adw::Application::builder().build()),
        );
        let (publisher, watch) = Subscription::channel();
        let (release, held) = mpsc::channel();
        let (started, ready) = mpsc::channel();
        glib::MainContext::new().block_on(async {
            // Simulate a read past the last cancellation point, with a watch
            // already attached. Only the test can let its answer through.
            let reading = alder_ui::tasks::start_blocking(move || {
                let _ = started.send(());
                let _ = held.recv();
                Reply {
                    listing: Ok(model::Listing::default()),
                    volumes: Ok(Vec::new()),
                    watch: Ok(watch),
                }
            });
            browser.track_read(first, reading);
            ready.recv_timeout(Duration::from_secs(5))?;
            browser.open_folder(home.clone());
            let wait_for_reads = async |count| {
                glib::future_with_timeout(Duration::from_secs(5), async {
                    while browser.reads_in_flight.get() != count {
                        glib::timeout_future(Duration::from_millis(1)).await;
                    }
                })
                .await
            };
            wait_for_reads(1).await?;
            let current = browser.state.borrow().clone();
            assert_eq!(current.current(), Some(&home));
            assert_eq!(current.entries().len(), 1);
            assert!(publisher.send(Change::Gone { path: old.clone() }));
            release.send(())?;
            wait_for_reads(0).await?;
            assert_eq!(*browser.state.borrow(), current);
            assert!(!publisher.send(Change::Gone { path: old }));

            // No callbacks can run during the burst. Keep only the newest
            // request behind the two outstanding reads.
            for folder in ["a", "b", "c"] {
                browser.open_folder(home.join(&alder_fileops::Name::new(folder)?));
            }
            browser.open_folder(home);
            assert_eq!(browser.reads_in_flight.get(), 2);
            assert_eq!(
                browser.queued.borrow().as_ref().map(|r| r.id),
                Some(browser.state.borrow().request())
            );
            wait_for_reads(0).await?;
            assert_eq!(browser.state.borrow().entries(), current.entries());
            Ok(())
        })
    }

    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn pending_and_failed_folders_focus_the_shortcut_frame()
    -> Result<(), Box<dyn std::error::Error>> {
        adw::init()?;
        let window = adw::ApplicationWindow::builder().build();
        let (home, _) = model::fixtures::home()?;
        let path = Path::parse("/missing")?;
        let (state, _) = model::step(home, Event::NewTab(path.clone()));
        let id = state.request();
        let browser = Browser::new(
            window.downgrade(),
            state,
            Source::Live(Live::new(path.clone())),
            crate::style::Style::load()?.icons,
            Host::new(&adw::Application::builder().build()),
        );
        browser.render(&window, None)?;
        window.present();
        let focused_frame = || {
            gtk::prelude::GtkWindowExt::focus(&window)
                .filter(|w| w.has_css_class("files") && w.root().is_some())
        };
        let loading = focused_frame().ok_or("no focus while loading")?;
        browser.redraw(Event::Listed(id, Err(FsError::NotFound(path))), None);
        let failure = focused_frame().ok_or("no focus after failure")?;
        assert_ne!(loading, failure);
        window.close();
        Ok(())
    }

    /// New folder and New document on real temporary directories: made under the proposed names,
    /// never over anything, undone by Undo, and refused (and then disabled) in a read-only folder.
    /// Run with `HOME` and `XDG_DATA_HOME` pointing at temporary folders.
    #[test]
    #[ignore = "requires a disposable GTK display and a temporary HOME"]
    fn new_folder_and_new_document_are_made_undone_and_refused_when_read_only()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::os::unix::fs::PermissionsExt;
        let home_dir = std::path::PathBuf::from(std::env::var("HOME")?);
        assert!(home_dir.to_string_lossy().contains("alder-make-test"));
        adw::init()?;
        let home = alder_fileops_gio::convert::path_of(&home_dir).ok_or("home")?;
        let (work, locked) = (home_dir.join("work"), home_dir.join("locked"));
        std::fs::create_dir_all(&work)?;
        std::fs::create_dir_all(&locked)?;
        std::fs::write(work.join("New document.txt"), "mine")?;
        let window = adw::ApplicationWindow::builder().build();
        let live = Live::new(home.clone());
        let state = model::step(State::default(), Event::PlacesChanged(live.places())).0;
        let state = model::step(
            state,
            Event::NewTab(home.join(&alder_fileops::Name::new("work")?)),
        )
        .0;
        let browser = Browser::new(
            window.downgrade(),
            state,
            Source::Live(live),
            crate::style::Style::load()?.icons,
            Host::new(&adw::Application::builder().build()),
        );
        window.present();
        browser.make(Make::Folder);
        browser.make(Make::Folder);
        browser.make(Make::Document);
        assert!(work.join("New folder").is_dir() && work.join("New folder (2)").is_dir());
        assert_eq!(
            std::fs::read_to_string(work.join("New document.txt"))?,
            "mine"
        );
        assert_eq!(
            std::fs::metadata(work.join("New document (2).txt"))?.len(),
            0
        );
        // Undo takes back the document, then the second folder.
        browser.undo();
        assert!(!work.join("New document (2).txt").exists());
        browser.undo();
        assert!(!work.join("New folder (2)").exists() && work.join("New folder").is_dir());

        // Read only: the first attempt is refused, and both commands are then disabled here.
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555))?;
        browser.dispatch(Event::GoTo(home.join(&alder_fileops::Name::new("locked")?)));
        browser.make(Make::Folder);
        assert!(!browser.state.borrow().can_make_here());
        assert_eq!(
            std::fs::read_dir(&locked)?.count(),
            0,
            "nothing left behind"
        );
        browser.make(Make::Document);
        assert_eq!(std::fs::read_dir(&locked)?.count(), 0);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755))?;
        window.close();
        Ok(())
    }

    #[test]
    #[ignore = "requires a disposable GTK display with GTK_A11Y=test"]
    fn grove_chip_keeps_the_named_button_and_its_folder_target()
    -> Result<(), Box<dyn std::error::Error>> {
        gtk::init()?;
        let (home, _) = model::fixtures::home()?;
        let path = Path::parse("/home/test/Groves/rust/src")?;
        let state = model::step(home, Event::GoTo(path)).0;
        let WindowView::Browser(view) = model::view(&state)? else {
            return Err("no browser".into());
        };
        let controls = Rc::new(Controls::new(&state, &view)?);
        let selected = Rc::new(Cell::new(None));
        let output = selected.clone();
        let actions = controls.clone();
        let bar = widgets::header(
            &controls.header,
            |_| {},
            move |i| output.set(actions.crumb(i)),
            |_| {},
        );
        let before = grove_crumb(&bar).ok_or("missing grove crumb")?;
        show_grove_chip(&bar, view.grove.as_ref().ok_or("missing chip")?);
        let after = grove_crumb(&bar).ok_or("lost grove crumb")?;
        assert_eq!(before, after);
        assert!(
            after
                .child()
                .is_some_and(|child| child.has_css_class("alder-chip"))
        );
        assert!(gtk::test_accessible_has_property(
            &after,
            gtk::AccessibleProperty::Label
        ));
        after.emit_clicked();
        assert_eq!(
            selected.take(),
            Some(Event::GoTo(Path::parse("/home/test/Groves/rust")?))
        );
        Ok(())
    }

    fn button_text(button: &gtk::Button) -> Option<String> {
        if let Some(label) = button.label() {
            return Some(label.to_string());
        }
        button
            .child()
            .and_then(|c| c.last_child())
            .and_then(|l| l.downcast::<gtk::Label>().ok())
            .map(|l| l.label().to_string())
    }

    fn find_button_by_text(root: &gtk::Widget, want: &str) -> Option<gtk::Button> {
        if let Some(btn) = root.downcast_ref::<gtk::Button>()
            && button_text(btn).as_deref() == Some(want)
        {
            return Some(btn.clone());
        }
        let mut child = root.first_child();
        while let Some(current) = child {
            if let Some(found) = find_button_by_text(&current, want) {
                return Some(found);
            }
            child = current.next_sibling();
        }
        None
    }

    fn collect_labels(root: &gtk::Widget, out: &mut Vec<String>) {
        if let Some(label) = root.downcast_ref::<gtk::Label>() {
            let text = label.label().to_string();
            if !text.is_empty() {
                out.push(text);
            }
        }
        let mut child = root.first_child();
        while let Some(current) = child {
            collect_labels(&current, out);
            child = current.next_sibling();
        }
    }

    fn find_tile_by_name(root: &gtk::Widget, want: &str) -> Option<gtk::Widget> {
        if root.has_css_class("files-tile") {
            let mut child = root.first_child();
            while let Some(current) = child {
                if current.has_css_class("files-name")
                    && let Some(label) = current.downcast_ref::<gtk::Label>()
                    && label.label().as_str() == want
                {
                    return Some(root.clone());
                }
                child = current.next_sibling();
            }
        }
        let mut child = root.first_child();
        while let Some(current) = child {
            if let Some(found) = find_tile_by_name(&current, want) {
                return Some(found);
            }
            child = current.next_sibling();
        }
        None
    }

    fn pump_until(
        host: &Host,
        timeout: std::time::Duration,
        mut done: impl FnMut() -> bool,
    ) -> bool {
        let start = std::time::Instant::now();
        let ctx = glib::MainContext::default();
        while start.elapsed() < timeout {
            for _ in 0..32 {
                if !ctx.iteration(false) {
                    break;
                }
            }
            host.tick();
            for _ in 0..32 {
                if !ctx.iteration(false) {
                    break;
                }
            }
            if done() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        done()
    }

    /// Drives the job popover (Keep both / Replace / Skip, Pause / Resume, Cancel) and the
    /// window toast's Undo button through real GTK widgets in a mapped window (#1218).
    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn job_popover_conflict_buttons_pause_cancel_and_toast_undo_work_in_gtk_window()
    -> Result<(), Box<dyn std::error::Error>> {
        use alder_fileops::job::{JobOp, Request};
        use alder_files_model::jobs::Phase;
        use std::{fs, time::Duration};

        adw::init()?;
        let dir = tempfile::tempdir()?;
        let p = |rel: &str| {
            alder_fileops_gio::convert::path_of(&dir.path().join(rel)).expect("UTF-8 path")
        };
        for sub in ["src", "dest", "src2", "dest2", "src3", "dest3"] {
            fs::create_dir_all(dir.path().join(sub))?;
        }
        fs::write(dir.path().join("src/plain.txt"), "plain-new")?;
        fs::write(dir.path().join("src/keep.txt"), "keep-new")?;
        fs::write(dir.path().join("dest/keep.txt"), "keep-old")?;
        fs::write(dir.path().join("src/replace.txt"), "replace-new")?;
        fs::write(dir.path().join("dest/replace.txt"), "replace-old")?;
        fs::write(dir.path().join("src/skip.txt"), "skip-new")?;
        fs::write(dir.path().join("dest/skip.txt"), "skip-old")?;

        let app = adw::Application::builder()
            .application_id("dev.alderlinux.Files.PopoverTest")
            .flags(adw::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(adw::gio::Cancellable::NONE)?;
        let window = adw::ApplicationWindow::builder()
            .default_width(1100)
            .default_height(700)
            .build();
        let host = Host::new(&app);
        let home = p("src");
        let browser = Browser::live(
            &window,
            home.clone(),
            crate::style::Style::load()?.icons,
            host.clone(),
        );
        browser.open_folder(home.clone());
        window.present();
        assert!(
            pump_until(&host, Duration::from_secs(5), || {
                window
                    .content()
                    .and_then(|c| find_tile_by_name(&c, "plain.txt"))
                    .is_some()
            }),
            "window did not load src folder"
        );

        // 1. Keep both / Replace / Skip clicked through real GTK buttons inside the job popover.
        browser.start(&Request {
            op: JobOp::Copy,
            sources: ["plain.txt", "keep.txt", "replace.txt", "skip.txt"]
                .map(|n| p(&format!("src/{n}")))
                .to_vec(),
            destination: p("dest"),
        });
        browser.jobs_ui.popup();

        let mut answered = Vec::new();
        for _ in 0..3 {
            let ready = pump_until(&host, Duration::from_secs(5), || {
                let Some(pop) = browser.jobs_ui.widget().popover() else {
                    return false;
                };
                find_button_by_text(pop.upcast_ref(), "Keep both").is_some()
            });
            assert!(ready, "expected conflict prompt in job popover");
            let pop = browser.jobs_ui.widget().popover().ok_or("no popover")?;
            let mut labels = Vec::new();
            collect_labels(pop.upcast_ref(), &mut labels);
            let choice = if labels.iter().any(|l| l.contains("keep.txt")) {
                answered.push("keep");
                "Keep both"
            } else if labels.iter().any(|l| l.contains("replace.txt")) {
                answered.push("replace");
                "Replace"
            } else if labels.iter().any(|l| l.contains("skip.txt")) {
                answered.push("skip");
                "Skip"
            } else {
                return Err(format!("unexpected conflict labels: {labels:?}").into());
            };
            let button = find_button_by_text(pop.upcast_ref(), choice)
                .ok_or_else(|| format!("missing `{choice}` button in popover"))?;
            button.emit_clicked();
            // Wait for this conflict to leave the waiting queue before looking for the next one.
            let target_len = answered.len();
            let _ = pump_until(&host, Duration::from_secs(2), || {
                let snaps = host.jobs().snapshots();
                snaps.is_empty()
                    || snaps[0].waiting.first().is_none_or(|q| {
                        !labels
                            .iter()
                            .any(|l| l.contains(q.name.as_str()) && target_len > 0)
                    })
            });
        }
        assert!(
            pump_until(&host, Duration::from_secs(5), || !host.jobs().busy()),
            "copy job did not finish after answering all 3 conflicts"
        );
        assert_eq!(answered.len(), 3);
        assert_eq!(
            fs::read_to_string(dir.path().join("dest/plain.txt"))?,
            "plain-new"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("dest/replace.txt"))?,
            "replace-new"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("dest/skip.txt"))?,
            "skip-old"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("dest/keep.txt"))?,
            "keep-old"
        );
        let kept_copy = fs::read_dir(dir.path().join("dest"))?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|n| n.starts_with("keep") && n != "keep.txt")
            .ok_or("Keep both did not produce a second copy")?;
        assert_eq!(
            fs::read_to_string(dir.path().join("dest").join(&kept_copy))?,
            "keep-new"
        );

        // 2. Pause -> Resume -> Cancel clicked through real GTK buttons inside the job popover.
        fs::write(dir.path().join("src2/wait.txt"), "new-wait")?;
        fs::write(dir.path().join("dest2/wait.txt"), "old-wait")?;
        browser.start(&Request {
            op: JobOp::Copy,
            sources: vec![p("src2/wait.txt")],
            destination: p("dest2"),
        });
        browser.jobs_ui.popup();
        // Wait for the job to reach the conflict prompt so the popover's shape is stable,
        // proving Pause -> Resume -> Pause updates the exact same button in place.
        assert!(
            pump_until(&host, Duration::from_secs(5), || {
                browser
                    .jobs_ui
                    .widget()
                    .popover()
                    .and_then(|pop| find_button_by_text(pop.upcast_ref(), "Keep both"))
                    .is_some()
            }),
            "expected wait.txt conflict in popover before pausing"
        );
        let pop = browser.jobs_ui.widget().popover().ok_or("no popover")?;
        let pause_btn = find_button_by_text(pop.upcast_ref(), "Pause")
            .ok_or("missing Pause button in popover")?;
        pause_btn.emit_clicked();
        assert!(
            pump_until(&host, Duration::from_secs(5), || {
                button_text(&pause_btn).as_deref() == Some("Resume")
                    && host
                        .jobs()
                        .snapshots()
                        .iter()
                        .any(|s| s.phase == Phase::Paused)
            }),
            "Pause button did not pause job and switch in-place to Resume"
        );
        pause_btn.emit_clicked();
        assert!(
            pump_until(&host, Duration::from_secs(5), || {
                button_text(&pause_btn).as_deref() == Some("Pause")
                    && host
                        .jobs()
                        .snapshots()
                        .iter()
                        .any(|s| s.phase == Phase::Running && !s.waiting.is_empty())
            }),
            "Resume button did not resume job"
        );
        let cancel_btn = find_button_by_text(pop.upcast_ref(), "Cancel")
            .ok_or("missing Cancel button in popover")?;
        cancel_btn.emit_clicked();
        assert!(
            pump_until(&host, Duration::from_secs(5), || !host.jobs().busy()),
            "Cancel button did not settle job"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("dest2/wait.txt"))?,
            "old-wait"
        );
        assert!(dir.path().join("src2/wait.txt").exists());

        // 3. Toast's Undo button clicked in the running GTK window restores a real Move.
        fs::write(dir.path().join("src3/move_me.txt"), "precious")?;
        browser.start(&Request {
            op: JobOp::Move,
            sources: vec![p("src3/move_me.txt")],
            destination: p("dest3"),
        });
        assert!(
            pump_until(&host, Duration::from_secs(5), || {
                !host.jobs().busy() && dir.path().join("dest3/move_me.txt").exists()
            }),
            "move job did not finish"
        );
        assert!(!dir.path().join("src3/move_me.txt").exists());
        let overlay = window
            .content()
            .and_downcast::<gtk::Overlay>()
            .ok_or("window has no toast overlay")?;
        let toast = overlay
            .last_child()
            .filter(|w| w.has_css_class("files-toast"))
            .ok_or("move did not show an undoable .files-toast")?;
        let undo_btn =
            find_button_by_text(&toast, "Undo").ok_or("missing Undo button on .files-toast")?;
        undo_btn.emit_clicked();
        assert!(
            pump_until(&host, Duration::from_secs(5), || {
                dir.path().join("src3/move_me.txt").exists()
            }),
            "clicking the toast Undo button did not restore the moved file"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("src3/move_me.txt"))?,
            "precious"
        );
        assert!(!dir.path().join("dest3/move_me.txt").exists());

        window.close();
        Ok(())
    }

    /// Drives in-window drag and drop (`apps/files/app/src/dnd.rs`) through the real GTK
    /// `DragSource` and `DropTarget` controllers attached to rendered folder/file tiles (#1218).
    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn in_window_drag_and_drop_moves_and_copies_real_files_via_gtk_controllers()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::{fs, time::Duration};

        adw::init()?;
        let dir = tempfile::tempdir()?;
        let p = |rel: &str| {
            alder_fileops_gio::convert::path_of(&dir.path().join(rel)).expect("UTF-8 path")
        };
        let work = dir.path().join("work");
        fs::create_dir_all(work.join("dest"))?;
        fs::write(work.join("alpha.txt"), "alpha-body")?;
        fs::write(work.join("beta.txt"), "beta-body")?;
        fs::write(work.join("clash.txt"), "incoming-clash")?;
        fs::write(work.join("dest/clash.txt"), "existing-clash")?;

        let app = adw::Application::builder()
            .application_id("dev.alderlinux.Files.DndTest")
            .flags(adw::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(adw::gio::Cancellable::NONE)?;
        let window = adw::ApplicationWindow::builder()
            .default_width(1100)
            .default_height(700)
            .build();
        let host = Host::new(&app);
        let work_path = p("work");
        let browser = Browser::live(
            &window,
            work_path.clone(),
            crate::style::Style::load()?.icons,
            host.clone(),
        );
        browser.open_folder(work_path.clone());
        window.present();

        // Wait for the live listing to load and GridView to realize the tile widgets.
        let loaded = pump_until(&host, Duration::from_secs(5), || {
            let Some(content) = window.content() else {
                return false;
            };
            find_tile_by_name(&content, "alpha.txt").is_some()
                && find_tile_by_name(&content, "dest").is_some()
        });
        assert!(loaded, "GridView did not realize alpha.txt and dest tiles");

        let root = window.content().ok_or("no window content")?;
        let alpha_tile = find_tile_by_name(&root, "alpha.txt").ok_or("missing alpha.txt tile")?;
        let dest_tile = find_tile_by_name(&root, "dest").ok_or("missing dest tile")?;

        let controller_of =
            |tile: &gtk::Widget| -> (Option<gtk::DragSource>, Option<gtk::DropTarget>) {
                let list = tile.observe_controllers();
                let mut src = None;
                let mut dst = None;
                for i in 0..list.n_items() {
                    if let Some(obj) = list.item(i) {
                        if let Ok(s) = obj.clone().downcast::<gtk::DragSource>() {
                            src = Some(s);
                        } else if let Ok(t) = obj.downcast::<gtk::DropTarget>() {
                            dst = Some(t);
                        }
                    }
                }
                (src, dst)
            };

        let (alpha_src, alpha_dst) = controller_of(&alpha_tile);
        let (dest_src, dest_dst) = controller_of(&dest_tile);
        let alpha_src = alpha_src.ok_or("file tile missing gtk::DragSource")?;
        assert!(
            alpha_dst.is_none(),
            "file tile must not have a gtk::DropTarget"
        );
        assert!(dest_src.is_some(), "folder tile missing gtk::DragSource");
        let dest_dst = dest_dst.ok_or("folder tile missing gtk::DropTarget")?;

        // 1. Trigger DragSource::prepare on alpha.txt -> real ContentProvider -> DropTarget::drop on dest.
        let provider: Option<gdk::ContentProvider> =
            alpha_src.emit_by_name("prepare", &[&0.0_f64, &0.0_f64]);
        let provider = provider.ok_or("DragSource::prepare returned no ContentProvider")?;
        let payload = provider.value(glib::types::Type::STRING)?;
        let accepted: bool =
            dest_dst.emit_by_name("drop", &[&glib::BoxedValue(payload), &10.0_f64, &10.0_f64]);
        assert!(accepted, "DropTarget::drop refused valid drag payload");

        assert!(
            pump_until(&host, Duration::from_secs(5), || {
                !host.jobs().busy() && work.join("dest/alpha.txt").exists()
            }),
            "drop onto dest folder did not move alpha.txt"
        );
        assert_eq!(
            fs::read_to_string(work.join("dest/alpha.txt"))?,
            "alpha-body"
        );
        assert!(!work.join("alpha.txt").exists());

        // 2. Reject empty/invalid drop payload.
        let rejected: bool = dest_dst.emit_by_name(
            "drop",
            &[&glib::BoxedValue("".to_value()), &10.0_f64, &10.0_f64],
        );
        assert!(!rejected, "empty drop payload must be refused");

        // 3. Dropping clash.txt onto dest meets the same conflict prompt in the job popover.
        let root = window.content().ok_or("no window content")?;
        let clash_tile = find_tile_by_name(&root, "clash.txt").ok_or("missing clash.txt tile")?;
        let dest_tile = find_tile_by_name(&root, "dest").ok_or("missing dest tile")?;
        let (clash_src, _) = controller_of(&clash_tile);
        let (_, dest_dst) = controller_of(&dest_tile);
        let clash_provider: Option<gdk::ContentProvider> = clash_src
            .ok_or("clash missing DragSource")?
            .emit_by_name("prepare", &[&0.0_f64, &0.0_f64]);
        let clash_val = clash_provider
            .ok_or("no clash ContentProvider")?
            .value(glib::types::Type::STRING)?;
        let accepted: bool = dest_dst.ok_or("dest missing DropTarget")?.emit_by_name(
            "drop",
            &[&glib::BoxedValue(clash_val), &10.0_f64, &10.0_f64],
        );
        assert!(accepted);
        browser.jobs_ui.popup();
        assert!(
            pump_until(&host, Duration::from_secs(5), || {
                browser
                    .jobs_ui
                    .widget()
                    .popover()
                    .and_then(|pop| find_button_by_text(pop.upcast_ref(), "Keep both"))
                    .is_some()
            }),
            "drop conflict did not surface in the job popover"
        );
        let keep_btn = browser
            .jobs_ui
            .widget()
            .popover()
            .and_then(|pop| find_button_by_text(pop.upcast_ref(), "Keep both"))
            .ok_or("missing Keep both button")?;
        keep_btn.emit_clicked();
        assert!(
            pump_until(&host, Duration::from_secs(5), || !host.jobs().busy()),
            "drop conflict job did not finish"
        );
        assert_eq!(
            fs::read_to_string(work.join("dest/clash.txt"))?,
            "existing-clash"
        );
        let kept = fs::read_dir(work.join("dest"))?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|n| n.starts_with("clash") && n != "clash.txt")
            .ok_or("Keep both after drop did not create kept copy")?;
        assert_eq!(
            fs::read_to_string(work.join("dest").join(&kept))?,
            "incoming-clash"
        );

        // 4. Copy drop (Ctrl+drag) copies without removing source; same-parent drop is ignored.
        let dest_key = browser
            .state
            .borrow()
            .entries()
            .iter()
            .find(|e| e.entry.name.as_str() == "dest")
            .map(model::Item::key)
            .ok_or("missing dest entry in state")?;
        let hooks = browser.dnd_hooks();
        (hooks.dropped)(vec![p("work/beta.txt")], &dest_key, true);
        assert!(
            pump_until(&host, Duration::from_secs(5), || {
                !host.jobs().busy() && work.join("dest/beta.txt").exists()
            }),
            "copy drop did not copy beta.txt"
        );
        assert!(work.join("beta.txt").exists(), "copy drop must keep source");
        assert_eq!(fs::read_to_string(work.join("dest/beta.txt"))?, "beta-body");

        // Dropping a file already inside `dest` onto `dest` does nothing.
        (hooks.dropped)(vec![p("work/dest/beta.txt")], &dest_key, false);
        assert!(!host.jobs().busy(), "same-parent drop must not start a job");

        window.close();
        Ok(())
    }
}
