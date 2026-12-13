//! [`Servers`] over gvfs (#783, #784): `g_file_mount_enclosing_volume` with a mount operation,
//! discovery through `network:///`, and bookmarks and recent addresses in Files' state file.
//!
//! # What is real and what is assumed
//!
//! - **The loop.** Mounting is asynchronous: the calls here return at once and the outcome is an
//!   event, delivered on the **default main context of the thread that called**
//!   [`connect`](Servers::connect), which must be the app's main thread (a GTK application runs
//!   it). [`GioServers`] is not `Send`.
//! - **The 20 seconds** ([`CONNECT_TIMEOUT`]) is enforced here with a `Cancellable` and a
//!   one-shot timeout; the clock stops while the person is being asked for a password and starts
//!   again after the answer, so thinking is not "unreachable".
//! - **Passwords** go to the keyring through GIO's own password saving
//!   (`GMountOperation:password-save`), by `keep`. Nothing writes a password to a file of ours:
//!   the state file holds addresses only. GIO has no call to delete a saved password, so
//!   [`forget`](Servers::forget) removes the bookmark and the recent address, not the keyring
//!   entry.
//! - **Reachable.** A connected server is reachable until `Lost`; a found one is; a bookmarked one
//!   is when `network:///` lists it. Nothing is probed.
//! - **Lost** is a mount that disappeared that this adapter did not unmount; the shared
//!   [`LostPlaces`] makes [`GioFs`](crate::GioFs) answer [`FsError::Disconnected`] below it.
//! - **A place** is the mount root's local path (gvfs' fuse mount, `/run/user/<uid>/gvfs/...`). A
//!   session without gvfs-fuse has no such path, and the connect ends as `NotSupported`.
//! - Logs carry the address without its user part ([`ServerAddress::redacted`]) and never a
//!   password.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use alder_fileops::servers::{CONNECT_TIMEOUT, CREDENTIAL_TRIES, RECENT_LIMIT};
use alder_fileops::{
    AskFor, ConnectError, ConnectId, Credentials, Feed, FsError, Keep, Mtime, Path, Scheme, Server,
    ServerAddress, ServerEvent, ServerKind, Servers,
};
use gio::prelude::*;

/// The places whose connection dropped, shared between the servers and the file adapter.
#[derive(Clone, Debug, Default)]
pub struct LostPlaces(Arc<Mutex<BTreeSet<Path>>>);

impl LostPlaces {
    pub fn mark(&self, place: &Path) {
        if let Ok(mut set) = self.0.lock() {
            set.insert(place.clone());
        }
    }

    pub fn clear(&self, place: &Path) {
        if let Ok(mut set) = self.0.lock() {
            set.remove(place);
        }
    }

    /// The lost place `path` is at or below, if any.
    pub fn under(&self, path: &Path) -> Option<Path> {
        let set = self.0.lock().ok()?;
        set.iter().find(|p| path.starts_with(p)).cloned()
    }
}

/// The GIO uri for an address (`https` is WebDAV over TLS: `davs`).
pub fn gio_uri(address: &ServerAddress) -> String {
    let scheme = match address.scheme() {
        Scheme::Https => "davs",
        Scheme::Smb => "smb",
        Scheme::Sftp => "sftp",
        Scheme::Nfs => "nfs",
        Scheme::Ftp => "ftp",
    };
    let user = address.user().map(|u| format!("{u}@")).unwrap_or_default();
    let port = address.port().map(|p| format!(":{p}")).unwrap_or_default();
    format!(
        "{scheme}://{user}{}{port}{}",
        address.host(),
        address.path()
    )
}

/// The address for a gvfs uri of one of the five kinds; `None` for anything else.
pub fn address_of_uri(uri: &str) -> Option<ServerAddress> {
    let (scheme, rest) = uri.split_once("://")?;
    let scheme = match scheme {
        "smb" | "sftp" | "nfs" | "ftp" => scheme,
        "ssh" => "sftp",
        "dav" => "http",
        "davs" => "https",
        _ => return None,
    };
    ServerAddress::parse(&format!("{scheme}://{rest}")).ok()
}

/// How a failed mount reads in the port's words. `timed_out` is this adapter's own 20-second
/// timer; `refused_after_asks` is set when the password was asked [`CREDENTIAL_TRIES`] times.
pub fn map_connect_error(
    error: Option<gio::IOErrorEnum>,
    timed_out: bool,
    refused_after_asks: bool,
    tried: &ServerAddress,
) -> ConnectError {
    if timed_out {
        return ConnectError::Unreachable {
            tried: tried.clone(),
            after: CONNECT_TIMEOUT,
        };
    }
    if refused_after_asks {
        return ConnectError::WrongCredentials;
    }
    match error {
        Some(gio::IOErrorEnum::Cancelled) => ConnectError::Cancelled,
        Some(
            gio::IOErrorEnum::TimedOut
            | gio::IOErrorEnum::HostUnreachable
            | gio::IOErrorEnum::HostNotFound,
        ) => ConnectError::Unreachable {
            tried: tried.clone(),
            after: CONNECT_TIMEOUT,
        },
        Some(gio::IOErrorEnum::NotSupported | gio::IOErrorEnum::NotMountableFile) => {
            ConnectError::NotSupported
        }
        Some(gio::IOErrorEnum::PermissionDenied | gio::IOErrorEnum::FailedHandled) => {
            ConnectError::WrongCredentials
        }
        Some(gio::IOErrorEnum::ConnectionRefused) => ConnectError::Refused,
        Some(_) | None => ConnectError::Refused,
    }
}

/// Files' state: bookmarks and recent addresses, one per line (`bookmark <address>`,
/// `recent <address>`). Addresses only; never a password.
pub fn parse_state(text: &str) -> (Vec<ServerAddress>, Vec<ServerAddress>) {
    let (mut bookmarks, mut recents) = (Vec::new(), Vec::new());
    for line in text.lines() {
        if let Some(a) = line
            .strip_prefix("bookmark ")
            .and_then(|a| ServerAddress::parse(a).ok())
        {
            bookmarks.push(a);
        } else if let Some(a) = line
            .strip_prefix("recent ")
            .and_then(|a| ServerAddress::parse(a).ok())
        {
            recents.push(a);
        }
    }
    recents.truncate(RECENT_LIMIT);
    (bookmarks, recents)
}

pub fn render_state(bookmarks: &[ServerAddress], recents: &[ServerAddress]) -> String {
    let mut out = String::new();
    for a in bookmarks {
        out.push_str(&format!("bookmark {a}\n"));
    }
    for a in recents.iter().take(RECENT_LIMIT) {
        out.push_str(&format!("recent {a}\n"));
    }
    out
}

fn same_server(a: &ServerAddress, b: &ServerAddress) -> bool {
    a.scheme() == b.scheme() && a.host() == b.host() && a.port() == b.port()
}

struct Pending {
    cancel: gio::Cancellable,
    op: gio::MountOperation,
    asking: Rc<Cell<bool>>,
}

struct Inner {
    next: u64,
    pending: BTreeMap<ConnectId, Pending>,
    feeds: Vec<alder_fileops::events::Sender<ServerEvent>>,
    bookmarks: Vec<ServerAddress>,
    recents: Vec<ServerAddress>,
    connected: BTreeMap<Path, ServerAddress>,
    /// Places this adapter is unmounting itself: not `Lost`.
    leaving: BTreeSet<Path>,
    state_file: std::path::PathBuf,
}

impl Inner {
    fn send(&mut self, event: ServerEvent) {
        self.feeds.retain(|f| f.send(event.clone()));
    }

    fn save(&self) {
        let text = render_state(&self.bookmarks, &self.recents);
        if let Some(dir) = self.state_file.parent()
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            tracing::warn!(error = %e, "could not make the folder for Files' state");
            return;
        }
        if let Err(e) = std::fs::write(&self.state_file, text) {
            tracing::warn!(error = %e, "could not save the bookmarks");
        }
    }
}

/// The adapter. Create it on the thread that runs the main loop.
pub struct GioServers {
    lost: LostPlaces,
    inner: Rc<RefCell<Inner>>,
}

impl GioServers {
    /// Servers whose bookmarks and recent addresses live in `state_file` (Files' state, not its
    /// configuration), and whose lost connections are published to `lost`.
    pub fn new(lost: LostPlaces, state_file: std::path::PathBuf) -> GioServers {
        let (bookmarks, recents) = std::fs::read_to_string(&state_file)
            .map(|t| parse_state(&t))
            .unwrap_or_default();
        GioServers {
            lost,
            inner: Rc::new(RefCell::new(Inner {
                next: 0,
                pending: BTreeMap::new(),
                feeds: Vec::new(),
                bookmarks,
                recents,
                connected: BTreeMap::new(),
                leaving: BTreeSet::new(),
                state_file,
            })),
        }
    }

    fn start(&mut self, address: &ServerAddress, remember: bool) -> Result<ConnectId, FsError> {
        let (id, cancel, op, asking) = {
            let mut inner = self.inner.borrow_mut();
            inner.next = inner.next.checked_add(1).ok_or(FsError::Io)?;
            let id = ConnectId::new(inner.next);
            let cancel = gio::Cancellable::new();
            let op = gio::MountOperation::new();
            let asking = Rc::new(Cell::new(false));
            inner.pending.insert(
                id,
                Pending {
                    cancel: cancel.clone(),
                    op: op.clone(),
                    asking: asking.clone(),
                },
            );
            (id, cancel, op, asking)
        };
        let asks = Rc::new(Cell::new(0u8));
        let exhausted = Rc::new(Cell::new(false));
        {
            let (inner, asks, exhausted, asking) = (
                self.inner.clone(),
                asks.clone(),
                exhausted.clone(),
                asking.clone(),
            );
            let host = address.host().to_owned();
            op.connect_ask_password(move |op, _message, _user, _domain, flags| {
                asks.set(asks.get().saturating_add(1));
                if asks.get() > CREDENTIAL_TRIES {
                    exhausted.set(true);
                    op.reply(gio::MountOperationResult::Aborted);
                    return;
                }
                asking.set(true);
                let ask_for = AskFor {
                    user: flags.contains(gio::AskPasswordFlags::NEED_USERNAME),
                    domain: flags.contains(gio::AskPasswordFlags::NEED_DOMAIN),
                    password: flags.contains(gio::AskPasswordFlags::NEED_PASSWORD),
                };
                inner.borrow_mut().send(ServerEvent::NeedsCredentials {
                    id,
                    realm: host.clone(),
                    ask_for,
                    again: asks.get() > 1,
                });
            });
        }
        // The 20 seconds: a one-shot timer that cancels the mount, re-armed while the person is
        // being asked.
        let timed_out = Rc::new(Cell::new(false));
        arm(cancel.clone(), asking.clone(), timed_out.clone());
        let file = gio::File::for_uri(&gio_uri(address));
        let (shared, tried) = (self.inner.clone(), address.clone());
        let lost = self.lost.clone();
        let flags = gio::MountMountFlags::NONE;
        let finished_file = file.clone();
        file.mount_enclosing_volume(flags, Some(&op), Some(&cancel), move |result| {
            let mut inner = shared.borrow_mut();
            inner.pending.remove(&id);
            let event = match result {
                Ok(()) => connected(&finished_file, &tried, remember, id, &mut inner, &lost),
                Err(e) if e.matches(gio::IOErrorEnum::AlreadyMounted) => {
                    connected(&finished_file, &tried, remember, id, &mut inner, &lost)
                }
                Err(e) => {
                    tracing::info!(address = %tried.redacted(), kind = ?e.kind::<gio::IOErrorEnum>(), "connect failed");
                    ServerEvent::Failed {
                        id,
                        error: map_connect_error(
                            e.kind::<gio::IOErrorEnum>(),
                            timed_out.get(),
                            exhausted.get(),
                            &tried,
                        ),
                    }
                }
            };
            inner.send(event);
        });
        Ok(id)
    }
}

fn arm(cancel: gio::Cancellable, asking: Rc<Cell<bool>>, timed_out: Rc<Cell<bool>>) {
    glib::timeout_add_seconds_local_once(
        u32::try_from(CONNECT_TIMEOUT.as_secs()).unwrap_or(20),
        move || {
            if cancel.is_cancelled() {
                return;
            }
            if asking.get() {
                arm(cancel, asking, timed_out);
            } else {
                timed_out.set(true);
                cancel.cancel();
            }
        },
    );
}

fn connected(
    file: &gio::File,
    address: &ServerAddress,
    remember: bool,
    id: ConnectId,
    inner: &mut Inner,
    lost: &LostPlaces,
) -> ServerEvent {
    let place = file
        .find_enclosing_mount(gio::Cancellable::NONE)
        .ok()
        .and_then(|m| m.root().path())
        .and_then(|p| crate::convert::path_of(&p));
    let Some(place) = place else {
        return ServerEvent::Failed {
            id,
            error: ConnectError::NotSupported,
        };
    };
    lost.clear(&place);
    inner.connected.insert(place.clone(), address.clone());
    inner.recents.retain(|a| !same_server(a, address));
    inner.recents.insert(0, address.clone());
    inner.recents.truncate(RECENT_LIMIT);
    if remember && !inner.bookmarks.iter().any(|b| same_server(b, address)) {
        inner.bookmarks.push(address.clone());
    }
    inner.save();
    ServerEvent::Connected { id, place }
}

/// Found servers: what `network:///` lists, in the five forms.
fn found() -> Vec<(String, ServerAddress)> {
    let root = gio::File::for_uri("network:///");
    let Ok(read) = root.enumerate_children(
        "standard::display-name,standard::target-uri",
        gio::FileQueryInfoFlags::NONE,
        gio::Cancellable::NONE,
    ) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while let Ok(Some(info)) = read.next_file(gio::Cancellable::NONE) {
        let Some(uri) = info.attribute_string("standard::target-uri") else {
            continue;
        };
        if let Some(address) = address_of_uri(uri.as_str()) {
            out.push((info.display_name().to_string(), address));
        }
    }
    out
}

impl Servers for GioServers {
    fn connect(&mut self, address: &ServerAddress, remember: bool) -> Result<ConnectId, FsError> {
        self.start(address, remember)
    }

    fn answer(
        &mut self,
        id: ConnectId,
        credentials: Credentials,
        keep: Keep,
    ) -> Result<(), FsError> {
        let inner = self.inner.borrow();
        let pending = inner
            .pending
            .get(&id)
            .filter(|p| p.asking.get())
            .ok_or(FsError::NoSuchConnection(id))?;
        let op = &pending.op;
        op.set_username(Some(&credentials.user));
        if let Some(domain) = &credentials.domain {
            op.set_domain(Some(domain));
        }
        op.set_password(Some(credentials.password.expose()));
        op.set_password_save(match keep {
            Keep::Never => gio::PasswordSave::Never,
            Keep::Session => gio::PasswordSave::ForSession,
            Keep::Forever => gio::PasswordSave::Permanently,
        });
        pending.asking.set(false);
        op.reply(gio::MountOperationResult::Handled);
        Ok(())
    }

    fn cancel(&mut self, id: ConnectId) -> Result<(), FsError> {
        let inner = self.inner.borrow();
        let pending = inner
            .pending
            .get(&id)
            .ok_or(FsError::NoSuchConnection(id))?;
        pending.cancel.cancel();
        if pending.asking.replace(false) {
            pending.op.reply(gio::MountOperationResult::Aborted);
        }
        Ok(())
    }

    fn servers(&self) -> Result<Vec<Server>, FsError> {
        let inner = self.inner.borrow();
        let found = found();
        let is_found = |a: &ServerAddress| found.iter().any(|(_, f)| same_server(f, a));
        let bookmarked = |a: &ServerAddress| inner.bookmarks.iter().any(|b| same_server(b, a));
        let mut rows: Vec<Server> = inner
            .connected
            .iter()
            .map(|(place, address)| Server {
                name: address.host().to_owned(),
                address: address.clone(),
                kind: ServerKind::Connected {
                    place: place.clone(),
                },
                bookmarked: bookmarked(address),
                reachable: self.lost.under(place).is_none(),
            })
            .collect();
        let connected = |a: &ServerAddress| inner.connected.values().any(|c| same_server(c, a));
        let mut others: Vec<Server> = found
            .iter()
            .filter(|(_, a)| !connected(a))
            .map(|(name, a)| Server {
                name: name.clone(),
                address: a.clone(),
                kind: ServerKind::Found,
                bookmarked: bookmarked(a),
                reachable: true,
            })
            .collect();
        for a in &inner.bookmarks {
            if connected(a) || others.iter().any(|s| same_server(&s.address, a)) {
                continue;
            }
            others.push(Server {
                name: a.host().to_owned(),
                address: a.clone(),
                kind: ServerKind::Bookmarked,
                bookmarked: true,
                reachable: is_found(a),
            });
        }
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        others.sort_by(|a, b| a.name.cmp(&b.name));
        rows.extend(others);
        Ok(rows)
    }

    fn bookmark(&mut self, address: &ServerAddress) -> Result<(), FsError> {
        let mut inner = self.inner.borrow_mut();
        if !inner.bookmarks.iter().any(|b| same_server(b, address)) {
            inner.bookmarks.push(address.clone());
            inner.save();
        }
        Ok(())
    }

    fn forget(&mut self, address: &ServerAddress) -> Result<(), FsError> {
        let mut inner = self.inner.borrow_mut();
        inner.bookmarks.retain(|b| !same_server(b, address));
        inner.recents.retain(|b| !same_server(b, address));
        inner.save();
        Ok(())
    }

    fn disconnect(&mut self, place: &Path) -> Result<(), FsError> {
        {
            let mut inner = self.inner.borrow_mut();
            if !inner.connected.contains_key(place) {
                return Err(FsError::NotFound(place.clone()));
            }
            inner.leaving.insert(place.clone());
        }
        let root = crate::convert::file(place);
        let mount = gio::VolumeMonitor::get()
            .mounts()
            .into_iter()
            .find(|m| m.root().path() == root.path());
        let result = match mount {
            Some(m) => glib::MainContext::default().block_on(m.unmount_with_operation_future(
                gio::MountUnmountFlags::NONE,
                gio::MountOperation::NONE,
            )),
            None => Ok(()),
        };
        let mut inner = self.inner.borrow_mut();
        inner.leaving.remove(place);
        match result {
            Ok(()) => {
                inner.connected.remove(place);
                self.lost.clear(place);
                inner.send(ServerEvent::Disconnected {
                    place: place.clone(),
                });
                Ok(())
            }
            Err(_e) => Err(FsError::Io),
        }
    }

    fn reconnect(&mut self, place: &Path) -> Result<ConnectId, FsError> {
        let address = self
            .inner
            .borrow()
            .connected
            .get(place)
            .cloned()
            .ok_or_else(|| FsError::NotFound(place.clone()))?;
        self.start(&address, false)
    }

    fn recent(&self) -> Result<Vec<ServerAddress>, FsError> {
        Ok(self.inner.borrow().recents.clone())
    }

    fn subscribe(&mut self) -> Result<Feed<ServerEvent>, FsError> {
        let (sender, feed) = Feed::channel();
        let first = self.inner.borrow().feeds.is_empty();
        self.inner.borrow_mut().feeds.push(sender);
        if first {
            // One monitor for all subscribers: a mount that goes away and was not ours is Lost;
            // `network:///` changing is a found or gone server.
            let (inner, lost) = (self.inner.clone(), self.lost.clone());
            gio::VolumeMonitor::get().connect_mount_removed(move |_, mount| {
                let Some(place) = mount
                    .root()
                    .path()
                    .and_then(|p| crate::convert::path_of(&p))
                else {
                    return;
                };
                let mut inner = inner.borrow_mut();
                if inner.connected.contains_key(&place) && !inner.leaving.contains(&place) {
                    lost.mark(&place);
                    let at = Mtime::new(u64::try_from(glib::real_time() / 1000).unwrap_or(0));
                    tracing::warn!("a network connection was lost");
                    inner.send(ServerEvent::Lost { place, at });
                }
            });
            let seen = Rc::new(RefCell::new(
                found().into_iter().map(|(_, a)| a).collect::<Vec<_>>(),
            ));
            let inner = self.inner.clone();
            if let Ok(monitor) = gio::File::for_uri("network:///")
                .monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
            {
                monitor.connect_changed(move |_, _, _, _| {
                    let now = found();
                    let mut before = seen.borrow_mut();
                    let mut inner = inner.borrow_mut();
                    for (name, a) in &now {
                        if !before.iter().any(|b| same_server(b, a)) {
                            let row = Server {
                                name: name.clone(),
                                address: a.clone(),
                                kind: ServerKind::Found,
                                bookmarked: inner.bookmarks.iter().any(|b| same_server(b, a)),
                                reachable: true,
                            };
                            inner.send(ServerEvent::Found(row));
                        }
                    }
                    for a in before.iter() {
                        if !now.iter().any(|(_, n)| same_server(n, a)) {
                            inner.send(ServerEvent::Gone(a.clone()));
                        }
                    }
                    *before = now.into_iter().map(|(_, a)| a).collect();
                });
                // The monitor lives as long as the process' main loop; it is cheap and shared.
                std::mem::forget(monitor);
            }
        }
        Ok(feed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(text: &str) -> ServerAddress {
        ServerAddress::parse(text).unwrap()
    }

    #[test]
    fn the_five_forms_map_to_gvfs_uris_and_back() {
        for (text, uri) in [
            ("smb://nas.local/Photos", "smb://nas.local/Photos"),
            (
                "sftp://rowan@pi.local:2222/x",
                "sftp://rowan@pi.local:2222/x",
            ),
            (
                "https://cloud.example.org/dav",
                "davs://cloud.example.org/dav",
            ),
            ("nfs://nas.local/export", "nfs://nas.local/export"),
            ("ftp://files.example.org/", "ftp://files.example.org/"),
        ] {
            assert_eq!(gio_uri(&a(text)), uri);
            assert_eq!(address_of_uri(uri), Some(a(text)), "{uri}");
        }
        assert_eq!(
            address_of_uri("ssh://pi.local/x"),
            Some(a("sftp://pi.local/x"))
        );
        assert_eq!(address_of_uri("mtp://phone/"), None);
        assert_eq!(address_of_uri("file:///tmp"), None);
    }

    #[test]
    fn errors_are_the_ones_the_pages_tell_apart() {
        let x = a("smb://nas.local/x");
        let m = |k, t, w| map_connect_error(k, t, w, &x);
        use gio::IOErrorEnum as E;
        assert!(
            matches!(m(Some(E::Cancelled), true, false), ConnectError::Unreachable { after, .. } if after <= CONNECT_TIMEOUT)
        );
        assert_eq!(m(Some(E::Cancelled), false, false), ConnectError::Cancelled);
        assert_eq!(
            m(Some(E::FailedHandled), false, true),
            ConnectError::WrongCredentials
        );
        assert_eq!(
            m(Some(E::PermissionDenied), false, false),
            ConnectError::WrongCredentials
        );
        assert!(matches!(
            m(Some(E::HostNotFound), false, false),
            ConnectError::Unreachable { .. }
        ));
        assert!(matches!(
            m(Some(E::TimedOut), false, false),
            ConnectError::Unreachable { .. }
        ));
        assert_eq!(
            m(Some(E::NotSupported), false, false),
            ConnectError::NotSupported
        );
        assert_eq!(
            m(Some(E::ConnectionRefused), false, false),
            ConnectError::Refused
        );
        // Wrong credentials are never shown as unreachable.
        assert!(!matches!(
            m(Some(E::PermissionDenied), false, true),
            ConnectError::Unreachable { .. }
        ));
    }

    #[test]
    fn the_state_file_holds_addresses_only_and_is_bounded() {
        let bookmarks = vec![a("smb://nas.local/Photos"), a("sftp://rowan@pi.local/x")];
        let recents: Vec<ServerAddress> =
            (0..12).map(|i| a(&format!("smb://h{i}.local/s"))).collect();
        let text = render_state(&bookmarks, &recents);
        assert!(!text.to_lowercase().contains("password"));
        let (b, r) = parse_state(&text);
        assert_eq!(b, bookmarks);
        assert_eq!(r.len(), RECENT_LIMIT);
        assert_eq!(r.first(), recents.first());
        // A line that is not an address is ignored, not an error.
        assert_eq!(parse_state("bookmark nonsense\nrecent \n").0.len(), 0);
    }

    #[test]
    fn a_lost_place_covers_everything_below_it() {
        let lost = LostPlaces::default();
        let place = Path::parse("/run/user/1000/gvfs/smb-share:server=nas").unwrap();
        let below = Path::parse("/run/user/1000/gvfs/smb-share:server=nas/photos/a.jpg").unwrap();
        assert_eq!(lost.under(&below), None);
        lost.mark(&place);
        assert_eq!(lost.under(&below), Some(place.clone()));
        assert_eq!(lost.under(&Path::parse("/home").unwrap()), None);
        lost.clear(&place);
        assert_eq!(lost.under(&below), None);
        assert_eq!(CONNECT_TIMEOUT, std::time::Duration::from_secs(20));
    }
}
