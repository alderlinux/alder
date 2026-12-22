//! Edge: connects to the compositor, binds `org_kde_plasma_window_management` and turns its
//! events into [`alder_shell_model::WindowEvent`]s.
//!
//! KWin 6.8 withholds this interface (and the screencast and fake-input ones) only from sandboxed
//! clients, that is Flatpak or a Wayland security context; an ordinary process is offered it, whatever
//! its desktop file says (docs/kwin-findings.md). [`connect`] reports a clear error if the global
//! is missing. Window handles come from `window_with_uuid` and are fetched with
//! `get_window_by_uuid`; `get_window` is broken in KWin 6.8.4 and must not be used.
//!
//! Virtual desktops come from `org_kde_plasma_virtual_desktop_management`, and a window's desktops
//! from `virtual_desktop_entered` and `virtual_desktop_left`.
//!
//! No threads: the caller polls [`KwinWindows::fd`] (for example from a GLib main loop) and calls
//! [`KwinWindows::dispatch`] when it is readable.

use std::collections::{BTreeSet, HashMap};
use std::os::fd::{AsRawFd, RawFd};
use std::sync::atomic::{AtomicU32, Ordering};

use alder_shell_model::{
    AppId, Desktop, DesktopEvent, DesktopId, Epoch, Window, WindowEvent, WindowId, WindowState,
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry::{self, WlRegistry},
};

pub mod clipboard;
pub mod thumbnail;

mod proto {
    #[expect(
        clippy::single_component_path_imports,
        reason = "the generated code names it as `super::wayland_client`"
    )]
    use wayland_client;
    use wayland_client::protocol::*;

    pub mod __interfaces {
        use wayland_client::backend as wayland_backend;
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/plasma-window-management.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/plasma-window-management.xml");
}
mod vd {
    #[expect(
        clippy::single_component_path_imports,
        reason = "the generated code names it as `super::wayland_client`"
    )]
    use wayland_client;

    pub mod __interfaces {
        use wayland_client::backend as wayland_backend;
        wayland_scanner::generate_interfaces!("protocols/plasma-virtual-desktop.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/plasma-virtual-desktop.xml");
}
use proto::org_kde_plasma_window::{self, OrgKdePlasmaWindow};
use proto::org_kde_plasma_window_management::{self, OrgKdePlasmaWindowManagement};
use vd::org_kde_plasma_virtual_desktop::{self, OrgKdePlasmaVirtualDesktop};
use vd::org_kde_plasma_virtual_desktop_management::{self, OrgKdePlasmaVirtualDesktopManagement};

const IFACE: &str = "org_kde_plasma_window_management";
/// Highest version we implement. From version 21 a window is announced before it is mapped.
const MAX_VERSION: u32 = 21;
/// `window_with_uuid` and `get_window_by_uuid` need version 13.
const MIN_VERSION: u32 = 13;

#[derive(Debug)]
pub enum Error {
    Connect(String),
    /// The global is not advertised: the process is sandboxed, or this is not KWin.
    NotAdvertised,
    Protocol(String),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Connect(e) => write!(f, "cannot connect to the compositor: {e}"),
            Error::NotAdvertised => write!(
                f,
                "{IFACE} is not offered to this process: it is running in a sandbox, or the \
                 compositor is not KWin"
            ),
            Error::Protocol(e) => write!(f, "wayland protocol error: {e}"),
        }
    }
}
impl std::error::Error for Error {}

/// Window `State` flags of the protocol that the model uses.
mod flag {
    pub const ACTIVE: u32 = 0x1;
    pub const MINIMIZED: u32 = 0x2;
    pub const DEMANDS_ATTENTION: u32 = 0x80;
    pub const SKIPTASKBAR: u32 = 0x1000;
}

fn decode_state(flags: u32) -> WindowState {
    WindowState {
        active: flags & flag::ACTIVE != 0,
        minimized: flags & flag::MINIMIZED != 0,
        demands_attention: flags & flag::DEMANDS_ATTENTION != 0,
        skip_taskbar: flags & flag::SKIPTASKBAR != 0,
    }
}

/// Everything the adapter reports, in the order it happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Window(WindowEvent),
    Desktop(DesktopEvent),
}

/// Which app each window counts as. A window KWin reports as transient for another is a dialog of
/// that window's app, whoever draws it: the portal's file picker and permission questions belong to
/// the program that asked (#1392). Without a parent a window is its own app's.
#[derive(Default)]
struct Lineage {
    /// The app id each window itself reports.
    own: HashMap<WindowId, AppId>,
    parent: HashMap<WindowId, WindowId>,
}

impl Lineage {
    /// The app id of the window at the top of `id`'s chain of parents that has reported one.
    fn app(&self, id: WindowId) -> Option<&AppId> {
        let mut at = id;
        let mut app = self.own.get(&id);
        // Bounded by the number of links, so a loop cannot hang us.
        for _ in 0..self.parent.len() {
            let Some(up) = self.parent.get(&at) else {
                break;
            };
            at = *up;
            app = self.own.get(&at).or(app);
        }
        app
    }

    /// `id` and every window below it: those whose answer a change to `id` can move.
    fn family(&self, id: WindowId) -> Vec<WindowId> {
        let mut family = vec![id];
        let mut i = 0;
        while let Some(at) = family.get(i).copied() {
            for (child, up) in &self.parent {
                if *up == at && !family.contains(child) {
                    family.push(*child);
                }
            }
            i += 1;
        }
        family
    }

    fn set_parent(&mut self, id: WindowId, parent: Option<WindowId>) {
        match parent {
            Some(up) => self.parent.insert(id, up),
            None => self.parent.remove(&id),
        };
    }

    /// Forget a closed window; returns the windows that stood below it.
    fn remove(&mut self, id: WindowId) -> Vec<WindowId> {
        let below = self.family(id).into_iter().filter(|w| *w != id).collect();
        self.own.remove(&id);
        self.parent.remove(&id);
        self.parent.retain(|_, up| *up != id);
        below
    }
}

/// A desktop whose first `done` has not arrived yet, or whose properties are changing.
struct DesktopState {
    name: String,
    position: u32,
    announced: bool,
    activated: bool,
    removed: bool,
}

/// A window whose `initial_state` has not arrived yet.
struct Pending {
    window: Window,
    got_initial: bool,
    /// Always true below version 21, which has no `mapped` event.
    mapped: bool,
}

/// Each connection a process makes gets the next epoch.
static NEXT_EPOCH: AtomicU32 = AtomicU32::new(1);

struct State {
    /// The connection these handles belong to. A handle from another epoch finds nothing in the
    /// maps below, so a request built from it does nothing.
    epoch: Epoch,
    proxies: HashMap<WindowId, OrgKdePlasmaWindow>,
    /// The compositor's uuid for each window: what KWin's D-Bus interfaces (screenshots) take.
    uuids: HashMap<WindowId, String>,
    /// The process KWin says each window belongs to.
    pids: HashMap<WindowId, u32>,
    pending: HashMap<WindowId, Pending>,
    lineage: Lineage,
    /// The compositor names desktops with strings; the model with small handles.
    desktop_ids: HashMap<String, DesktopId>,
    next_desktop: u32,
    desktop_proxies: HashMap<DesktopId, OrgKdePlasmaVirtualDesktop>,
    desktops: HashMap<DesktopId, DesktopState>,
    out: Vec<Event>,
}

impl State {
    fn desktop_id(&mut self, name: &str) -> DesktopId {
        if let Some(id) = self.desktop_ids.get(name) {
            return *id;
        }
        let id = DesktopId::new(self.epoch, self.next_desktop);
        self.next_desktop = self.next_desktop.wrapping_add(1);
        self.desktop_ids.insert(name.to_owned(), id);
        id
    }
    /// Report the app each of these windows now counts as.
    fn emit_apps(&mut self, ids: Vec<WindowId>) {
        for id in ids {
            if let Some(app) = self.lineage.app(id).cloned() {
                self.emit(id, WindowEvent::AppChanged(id, app));
            }
        }
    }
    fn is_pending(&self, id: WindowId) -> bool {
        self.pending.contains_key(&id)
    }
    /// A window becomes visible to the model once its initial state is in and it is mapped.
    fn promote(&mut self, id: WindowId) {
        if self
            .pending
            .get(&id)
            .is_some_and(|p| p.got_initial && p.mapped)
            && let Some(p) = self.pending.remove(&id)
        {
            self.out.push(Event::Window(WindowEvent::Opened(p.window)));
        }
    }
    fn emit(&mut self, id: WindowId, ev: WindowEvent) {
        // Until `initial_state`, accumulate into the pending window instead of emitting.
        if let Some(p) = self.pending.get_mut(&id) {
            match ev {
                WindowEvent::TitleChanged(_, t) => p.window.title = t,
                WindowEvent::AppChanged(_, a) => p.window.app = a,
                WindowEvent::IconChanged(_, i) => p.window.icon = i,
                WindowEvent::StateChanged(_, s) => p.window.state = s,
                WindowEvent::EnteredDesktop(_, d) => {
                    p.window.desktops.insert(d);
                }
                WindowEvent::LeftDesktop(_, d) => {
                    p.window.desktops.remove(&d);
                }
                WindowEvent::Opened(_) | WindowEvent::Closed(_) => {}
            }
        } else {
            self.out.push(Event::Window(ev));
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // The registry is only used for the initial roundtrip in `connect`.
    }
}

impl Dispatch<OrgKdePlasmaWindowManagement, ()> for State {
    fn event(
        state: &mut Self,
        mgr: &OrgKdePlasmaWindowManagement,
        event: org_kde_plasma_window_management::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        use org_kde_plasma_window_management::Event as E;
        if let E::WindowWithUuid { id, uuid } = event {
            // Bound at version >= 13, so the server sends `window_with_uuid`. We must fetch the
            // window with `get_window_by_uuid`: KWin 6.8's `get_window` (by internal id) is missing a
            // `return` after the success path, so it goes on to create a second, temporary resource
            // under the same object id and sends `unmapped` for it. See FINDINGS.md.
            let wid = WindowId::new(state.epoch, id);
            if state.proxies.contains_key(&wid) {
                return;
            }
            let proxy = mgr.get_window_by_uuid(uuid.clone(), qh, wid);
            state.uuids.insert(wid, uuid);
            state.proxies.insert(wid, proxy);
            state.pending.insert(
                wid,
                Pending {
                    window: Window::new(wid, AppId::unknown()),
                    got_initial: false,
                    mapped: mgr.version() < 21,
                },
            );
        }
    }

    wayland_client::event_created_child!(
        State,
        OrgKdePlasmaWindowManagement,
        [
        // Unused: windows are created by our own `get_window` request, not by the server.
    ]
    );
}

impl Dispatch<OrgKdePlasmaWindow, WindowId> for State {
    fn event(
        state: &mut Self,
        proxy: &OrgKdePlasmaWindow,
        event: org_kde_plasma_window::Event,
        id: &WindowId,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use org_kde_plasma_window::Event as E;
        let id = *id;
        match event {
            E::TitleChanged { title } => state.emit(id, WindowEvent::TitleChanged(id, title)),
            E::AppIdChanged { app_id } => {
                state.lineage.own.insert(id, AppId::new(&app_id));
                state.emit_apps(state.lineage.family(id));
            }
            E::ParentWindow { parent } => {
                let parent = parent.and_then(|p| p.data::<WindowId>().copied());
                state.lineage.set_parent(id, parent);
                state.emit_apps(state.lineage.family(id));
            }
            E::ThemedIconNameChanged { name } => {
                let n = (!name.is_empty()).then_some(name);
                state.emit(id, WindowEvent::IconChanged(id, n))
            }
            E::VirtualDesktopEntered { id: name } => {
                let d = state.desktop_id(&name);
                state.emit(id, WindowEvent::EnteredDesktop(id, d))
            }
            E::VirtualDesktopLeft { is: name } => {
                let d = state.desktop_id(&name);
                state.emit(id, WindowEvent::LeftDesktop(id, d))
            }
            E::StateChanged { flags } => {
                state.emit(id, WindowEvent::StateChanged(id, decode_state(flags)))
            }
            E::PidChanged { pid } => {
                state.pids.insert(id, pid);
            }
            E::InitialState => {
                if let Some(p) = state.pending.get_mut(&id) {
                    p.got_initial = true;
                }
                state.promote(id);
            }
            E::Mapped => {
                if let Some(p) = state.pending.get_mut(&id) {
                    p.mapped = true;
                }
                state.promote(id);
            }
            E::Unmapped => {
                let was_pending = state.is_pending(id);
                state.pending.remove(&id);
                state.proxies.remove(&id);
                state.uuids.remove(&id);
                state.pids.remove(&id);
                let orphans = state.lineage.remove(id);
                state.emit_apps(orphans);
                proxy.destroy();
                if !was_pending {
                    state.out.push(Event::Window(WindowEvent::Closed(id)));
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<OrgKdePlasmaVirtualDesktopManagement, ()> for State {
    fn event(
        state: &mut Self,
        mgr: &OrgKdePlasmaVirtualDesktopManagement,
        event: org_kde_plasma_virtual_desktop_management::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        use org_kde_plasma_virtual_desktop_management::Event as E;
        match event {
            E::DesktopCreated {
                desktop_id,
                position,
            } => {
                let id = state.desktop_id(&desktop_id);
                if state.desktop_proxies.contains_key(&id) {
                    return;
                }
                let proxy = mgr.get_virtual_desktop(desktop_id, qh, id);
                state.desktop_proxies.insert(id, proxy);
                state.desktops.insert(
                    id,
                    DesktopState {
                        name: String::new(),
                        position,
                        announced: false,
                        activated: false,
                        removed: false,
                    },
                );
            }
            E::DesktopRemoved { desktop_id } => {
                let id = state.desktop_id(&desktop_id);
                state.drop_desktop(id);
            }
            E::Done | E::Rows { .. } => {}
        }
    }
}

impl State {
    fn drop_desktop(&mut self, id: DesktopId) {
        self.desktop_proxies.remove(&id);
        if let Some(d) = self.desktops.remove(&id)
            && d.announced
        {
            self.out.push(Event::Desktop(DesktopEvent::Removed(id)));
        }
    }
}

impl Dispatch<OrgKdePlasmaVirtualDesktop, DesktopId> for State {
    fn event(
        state: &mut Self,
        _: &OrgKdePlasmaVirtualDesktop,
        event: org_kde_plasma_virtual_desktop::Event,
        id: &DesktopId,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use org_kde_plasma_virtual_desktop::Event as E;
        let id = *id;
        let Some(d) = state.desktops.get_mut(&id) else {
            return;
        };
        match event {
            E::Name { name } => d.name = name,
            E::Position { index } => d.position = index,
            E::Activated => d.activated = true,
            E::Deactivated => d.activated = false,
            E::Removed => d.removed = true,
            E::Done => {
                if d.removed {
                    state.drop_desktop(id);
                    return;
                }
                let (name, position) = (d.name.clone(), d.position);
                let first = !d.announced;
                d.announced = true;
                let activated = d.activated;
                // Renames and moves are idempotent in the model, so repeat them on every `done`.
                if first {
                    state.out.push(Event::Desktop(DesktopEvent::Added(Desktop {
                        id,
                        name,
                        position,
                    })));
                } else {
                    state
                        .out
                        .push(Event::Desktop(DesktopEvent::Renamed(id, name)));
                    state
                        .out
                        .push(Event::Desktop(DesktopEvent::Moved(id, position)));
                }
                if activated {
                    state.out.push(Event::Desktop(DesktopEvent::Current(id)));
                }
            }
            E::DesktopId { .. } | E::OutputEntered { .. } => {}
        }
    }
}

/// A live connection to KWin's window list.
pub struct KwinWindows {
    conn: Connection,
    queue: EventQueue<State>,
    state: State,
    raw_fd: RawFd,
    /// The version we bound, for diagnostics.
    pub version: u32,
    /// Whether virtual desktops are available (the global was advertised).
    pub has_desktops: bool,
}

/// Connect to `$WAYLAND_DISPLAY` and bind the window-management interface.
pub fn connect() -> Result<KwinWindows, Error> {
    let conn = Connection::connect_to_env().map_err(|e| Error::Connect(e.to_string()))?;
    let (list, mut queue) =
        registry_queue_init::<State>(&conn).map_err(|e| Error::Protocol(e.to_string()))?;
    let qh = queue.handle();
    let adv = list
        .contents()
        .with_list(|l| l.iter().find(|g| g.interface == IFACE).map(|g| g.version))
        .ok_or(Error::NotAdvertised)?;
    if adv < MIN_VERSION {
        return Err(Error::Protocol(format!(
            "{IFACE} v{adv} is too old (need v{MIN_VERSION})"
        )));
    }
    let version = adv.min(MAX_VERSION);
    let _mgr: OrgKdePlasmaWindowManagement = list
        .bind(&qh, version..=version, ())
        .map_err(|e| Error::Protocol(e.to_string()))?;
    let has_desktops = list
        .contents()
        .with_list(|l| {
            l.iter()
                .find(|g| g.interface == "org_kde_plasma_virtual_desktop_management")
                .map(|g| g.version)
        })
        .and_then(|v| {
            let v = v.min(4);
            list.bind::<OrgKdePlasmaVirtualDesktopManagement, _, _>(&qh, v..=v, ())
                .ok()
        })
        .is_some();
    let mut state = State {
        epoch: Epoch::new(NEXT_EPOCH.fetch_add(1, Ordering::Relaxed)),
        proxies: HashMap::new(),
        uuids: HashMap::new(),
        pids: HashMap::new(),
        pending: HashMap::new(),
        lineage: Lineage::default(),
        desktop_ids: HashMap::new(),
        next_desktop: 0,
        desktop_proxies: HashMap::new(),
        desktops: HashMap::new(),
        out: Vec::new(),
    };
    // First roundtrip: window and desktop ids. Second: each one's initial state. Third: anything
    // those answers asked for (a window's desktops name desktops that may be new).
    for _ in 0..3 {
        queue
            .roundtrip(&mut state)
            .map_err(|e| Error::Protocol(e.to_string()))?;
    }
    let raw_fd = conn
        .prepare_read()
        .map(|g| g.connection_fd().as_raw_fd())
        .ok_or_else(|| Error::Protocol("no connection fd".into()))?;
    Ok(KwinWindows {
        conn,
        queue,
        state,
        raw_fd,
        version,
        has_desktops,
    })
}

impl KwinWindows {
    /// The socket to poll for readability.
    pub fn fd(&self) -> RawFd {
        self.raw_fd
    }

    /// Windows already open when we connected, plus anything since, in event form.
    pub fn dispatch(&mut self) -> Result<Vec<Event>, Error> {
        if let Some(guard) = self.conn.prepare_read() {
            // The caller polled the fd, so this does not block for long. A WouldBlock is fine.
            if let Err(e) = guard.read() {
                // WouldBlock is expected when another reader already drained the socket.
                if !matches!(&e, wayland_client::backend::WaylandError::Io(io) if io.kind() == std::io::ErrorKind::WouldBlock)
                {
                    return Err(Error::Protocol(e.to_string()));
                }
            }
        }
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(|e| Error::Protocol(e.to_string()))?;
        self.flush();
        Ok(std::mem::take(&mut self.state.out))
    }

    fn flush(&self) {
        if let Err(e) = self.conn.flush() {
            tracing::warn!("window list: flush failed: {e}");
        }
    }

    /// Events produced by the initial roundtrips in [`connect`].
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.state.out)
    }

    /// Focus (and un-minimise) a window.
    pub fn activate(&self, id: WindowId) {
        if let Some(p) = self.state.proxies.get(&id) {
            p.set_state(flag::ACTIVE | flag::MINIMIZED, flag::ACTIVE);
            self.flush();
        }
    }

    pub fn minimize(&self, id: WindowId) {
        if let Some(p) = self.state.proxies.get(&id) {
            p.set_state(flag::MINIMIZED, flag::MINIMIZED);
            self.flush();
        }
    }

    /// Ask KWin to show a desktop.
    pub fn activate_desktop(&self, id: DesktopId) {
        if let Some(p) = self.state.desktop_proxies.get(&id) {
            p.request_activate();
            self.flush();
        }
    }

    /// KWin's uuid for a window, as its D-Bus interfaces name it (with braces).
    pub fn uuid(&self, id: WindowId) -> Option<&str> {
        self.state.uuids.get(&id).map(String::as_str)
    }

    /// The windows belonging to any of these processes.
    pub fn windows_of(&self, pids: &BTreeSet<u32>) -> Vec<WindowId> {
        let owned = |(id, pid): (&WindowId, &u32)| pids.contains(pid).then_some(*id);
        self.state.pids.iter().filter_map(owned).collect()
    }

    /// Wait until the compositor has seen every request made so far. A caller that drops the
    /// connection right after [`close`](Self::close) needs this.
    pub fn sync(&mut self) -> Result<(), Error> {
        self.queue
            .roundtrip(&mut self.state)
            .map(|_| ())
            .map_err(|e| Error::Protocol(e.to_string()))
    }

    /// Ask a window to close, as its title bar's button does.
    pub fn close(&self, id: WindowId) {
        if let Some(p) = self.state.proxies.get(&id) {
            p.close();
            self.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lineage() -> (Lineage, [WindowId; 3]) {
        let ids = [1, 2, 3].map(|n| WindowId::new(Epoch::new(1), n));
        let mut l = Lineage::default();
        for (id, app) in ids.iter().zip(["editor", "portal", "portal"]) {
            l.own.insert(*id, AppId::new(app));
        }
        (l, ids)
    }

    #[test]
    fn a_dialog_counts_as_its_parents_app() {
        let (mut l, [app, picker, confirm]) = lineage();
        assert_eq!(l.app(picker), Some(&AppId::new("portal")));
        l.set_parent(confirm, Some(picker));
        l.set_parent(picker, Some(app));
        assert_eq!(l.app(picker), Some(&AppId::new("editor")));
        assert_eq!(l.app(confirm), Some(&AppId::new("editor")));
        assert_eq!(l.app(app), Some(&AppId::new("editor")));
        assert_eq!(l.family(app).len(), 3);
        l.set_parent(picker, None);
        assert_eq!(l.app(confirm), Some(&AppId::new("portal")));
    }

    #[test]
    fn closing_the_parent_gives_the_dialog_its_own_app_back() {
        let (mut l, [app, picker, _]) = lineage();
        l.set_parent(picker, Some(app));
        assert_eq!(l.remove(app), vec![picker]);
        assert_eq!(l.app(picker), Some(&AppId::new("portal")));
    }

    #[test]
    fn a_loop_of_parents_ends() {
        let (mut l, [a, b, _]) = lineage();
        l.set_parent(a, Some(b));
        l.set_parent(b, Some(a));
        assert!(l.app(a).is_some());
        assert_eq!(l.family(a).len(), 2);
    }
    #[test]
    fn decodes_flags() {
        let s = decode_state(flag::ACTIVE | flag::SKIPTASKBAR | 0x100);
        assert!(s.active && s.skip_taskbar && !s.minimized && !s.demands_attention);
        let s = decode_state(flag::MINIMIZED | flag::DEMANDS_ATTENTION);
        assert!(!s.active && s.minimized && s.demands_attention);
    }
}
