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
    ServerAddress, ServerEvent, ServerKind, Servers, Trust, TrustKind, TrustQuestion,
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

/// The identities the person said `Always` to, one per line (`trust <host> <fingerprint>`).
pub fn parse_trusted(text: &str) -> BTreeSet<(String, String)> {
    text.lines()
        .filter_map(|line| line.strip_prefix("trust "))
        .filter_map(|rest| rest.split_once(' '))
        .map(|(host, fingerprint)| (host.to_owned(), fingerprint.to_owned()))
        .collect()
}

pub fn render_trusted(trusted: &BTreeSet<(String, String)>) -> String {
    trusted
        .iter()
        .map(|(host, fingerprint)| format!("trust {host} {fingerprint}\n"))
        .collect()
}

/// What GVfs asks about a server's identity, in the contract's words. A multiple-choice question
/// that offers `Log In Anyway` is an SSH host key; any other is a certificate. The fingerprint,
/// signer and expiry are read from the text GVfs shows (`Fingerprint (SHA1): ..`, `Verified by:
/// ..`, `Expires: ..`, or an `SHA256:` token for a host key); a field that is not there is empty.
/// A message that says the identity changed sets `changed`.
pub fn trust_question(host: &str, message: &str, choices: &[String]) -> TrustQuestion {
    let kind = if choices.iter().any(|c| c == FIRST_USE_CHOICE) {
        TrustKind::HostKey
    } else {
        TrustKind::Certificate
    };
    let field = |label: &str| {
        message
            .lines()
            .find_map(|l| l.trim().strip_prefix(label).map(|v| v.trim().to_owned()))
    };
    let sent = message
        .split_once("The identity sent by the remote computer is \u{201c}")
        .and_then(|(_, rest)| rest.split_once('\u{201d}'))
        .map(|(identity, _)| identity.to_owned())
        // ssh did not pass the fingerprint on: GVfs shows three question marks.
        .filter(|identity| identity != "???");
    let fingerprint = field("Fingerprint (SHA1):")
        .or(sent)
        .or_else(|| field("Fingerprint:"))
        .or_else(|| {
            message
                .split_whitespace()
                .find(|w| {
                    w.trim_matches(|c: char| {
                        !c.is_alphanumeric() && c != ':' && c != '/' && c != '+' && c != '='
                    })
                    .starts_with("SHA256:")
                })
                .map(|w| {
                    w.trim_matches(|c: char| {
                        !c.is_alphanumeric() && c != ':' && c != '/' && c != '+' && c != '='
                    })
                    .to_owned()
                })
        })
        .unwrap_or_default();
    let identity = field("Identity:");
    let signer = field("Verified by:").filter(|v| Some(v) != identity.as_ref());
    let lower = message.to_lowercase();
    TrustQuestion {
        kind,
        host: host.to_owned(),
        fingerprint,
        signer,
        expires: field("Expires:"),
        changed: lower.contains("has changed")
            || lower.contains("changed")
                && kind == TrustKind::HostKey
                && lower.contains("identification"),
    }
}

fn same_server(a: &ServerAddress, b: &ServerAddress) -> bool {
    a.scheme() == b.scheme() && a.host() == b.host() && a.port() == b.port()
}

/// A question about identity that waits for `trust`: its choices and what was shown.
type Waiting = Rc<RefCell<Option<(Vec<String>, TrustQuestion)>>>;

struct Pending {
    cancel: gio::Cancellable,
    op: gio::MountOperation,
    asking: Rc<Cell<bool>>,
    /// The choices of a question about the server's identity while it waits for `trust`.
    trust: Waiting,
    /// Set by `trust(No)`: the connect ends as `NotTrusted`.
    declined: Rc<Cell<bool>>,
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
    /// Identities said `Always` to: (host, fingerprint).
    trusted: BTreeSet<(String, String)>,
}

impl Inner {
    fn send(&mut self, event: ServerEvent) {
        self.feeds.retain(|f| f.send(event.clone()));
    }

    fn save(&self) {
        let text = render_state(&self.bookmarks, &self.recents) + &render_trusted(&self.trusted);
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
    /// GIO frees its volume monitor, and the handlers on it, when the last reference goes; this
    /// one keeps `Lost` coming for as long as the adapter lives.
    _monitor: gio::VolumeMonitor,
}

impl GioServers {
    /// Servers whose bookmarks and recent addresses live in `state_file` (Files' state, not its
    /// configuration), and whose lost connections are published to `lost`.
    pub fn new(lost: LostPlaces, state_file: std::path::PathBuf) -> GioServers {
        let text = std::fs::read_to_string(&state_file).unwrap_or_default();
        let (bookmarks, recents) = parse_state(&text);
        let trusted = parse_trusted(&text);
        GioServers {
            lost,
            _monitor: gio::VolumeMonitor::get(),
            inner: Rc::new(RefCell::new(Inner {
                next: 0,
                pending: BTreeMap::new(),
                feeds: Vec::new(),
                bookmarks,
                recents,
                connected: BTreeMap::new(),
                leaving: BTreeSet::new(),
                state_file,
                trusted,
            })),
        }
    }

    fn start(&mut self, address: &ServerAddress, remember: bool) -> Result<ConnectId, FsError> {
        let (id, cancel, op, asking, trusting, declined) = {
            let mut inner = self.inner.borrow_mut();
            inner.next = inner.next.checked_add(1).ok_or(FsError::Io)?;
            let id = ConnectId::new(inner.next);
            let cancel = gio::Cancellable::new();
            let op = gio::MountOperation::new();
            let asking = Rc::new(Cell::new(false));
            let trusting = Rc::new(RefCell::new(None));
            let declined = Rc::new(Cell::new(false));
            inner.pending.insert(
                id,
                Pending {
                    cancel: cancel.clone(),
                    op: op.clone(),
                    asking: asking.clone(),
                    trust: trusting.clone(),
                    declined: declined.clone(),
                },
            );
            (id, cancel, op, asking, trusting, declined)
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
                // The class handler runs after ours and answers `Unhandled`, which fails the
                // mount before the person has seen the question. Our answer comes later, from
                // `answer`, so the emission stops here.
                op.stop_signal_emission_by_name("ask-password");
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
        // Questions about the server's identity. GVfs asks them as multiple choice: an SSH host
        // key seen for the first time offers "Log In Anyway", a certificate the system does not
        // trust offers "Yes" and "No". Somebody subscribed is asked (`NeedsTrust`, answered by
        // `trust`); with nobody to ask, a first-seen host key is accepted (ssh remembers it) and
        // anything else is declined, and the connect ends as `NotTrusted`.
        {
            let (inner, asking, trusting, declined) = (
                self.inner.clone(),
                asking.clone(),
                trusting.clone(),
                declined.clone(),
            );
            let host = address.host().to_owned();
            // gio-rs does not generate this signal, so it is connected by name.
            op.connect_local("ask-question", false, move |values| {
                let op = values.first()?.get::<gio::MountOperation>().ok()?;
                let message = values.get(1)?.get::<String>().ok()?;
                let choices: Vec<String> = values
                    .get(2)?
                    .get::<glib::StrV>()
                    .ok()?
                    .iter()
                    .map(|c| c.to_string())
                    .collect();
                // The class handler runs after ours and would answer `Unhandled`.
                op.stop_signal_emission_by_name("ask-question");
                let question = trust_question(&host, &message, &choices);
                let already = inner
                    .borrow()
                    .trusted
                    .contains(&(host.clone(), question.fingerprint.clone()))
                    && !question.fingerprint.is_empty();
                if already {
                    answer_question(&op, &choices, true, &declined);
                } else {
                    let first_use = question.kind == TrustKind::HostKey && !question.changed;
                    *trusting.borrow_mut() = Some((choices.clone(), question.clone()));
                    asking.set(true);
                    let nobody = {
                        let mut inner = inner.borrow_mut();
                        inner.send(ServerEvent::NeedsTrust { id, question });
                        inner.feeds.is_empty()
                    };
                    if nobody {
                        // Nobody to ask: the defaults.
                        trusting.borrow_mut().take();
                        asking.set(false);
                        answer_question(&op, &choices, first_use, &declined);
                    }
                }
                None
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
                        error: if declined.get() || identity_refused(e.message()) {
                            ConnectError::NotTrusted
                        } else {
                            map_connect_error(
                                reclassified(e.kind::<gio::IOErrorEnum>(), e.message()),
                                timed_out.get(),
                                exhausted.get(),
                                &tried,
                            )
                        },
                    }
                }
            };
            let place = match &event {
                ServerEvent::Connected { place, .. } => Some(place.clone()),
                _ => None,
            };
            inner.send(event);
            drop(inner);
            if let Some(place) = place {
                probe(shared.clone(), lost.clone(), place);
            }
        });
        Ok(id)
    }
}

/// A changed SSH host key is not asked about: ssh refuses it, and GVfs reports a plain failure
/// whose text says so (seen in the VM, #850). That is `NotTrusted`, not `Refused`.
pub fn identity_refused(message: &str) -> bool {
    message.contains("Host key verification failed")
}

/// GVfs's SMB backend reports a server that does not answer as a plain `Failed` whose text says
/// "Connection timed out" (seen in the VM, #784); the kind alone would show it as refused.
pub fn reclassified(kind: Option<gio::IOErrorEnum>, message: &str) -> Option<gio::IOErrorEnum> {
    let text = message.to_lowercase();
    let silent = ["timed out", "unreachable", "no route to host"]
        .iter()
        .any(|phrase| text.contains(phrase));
    match kind {
        Some(gio::IOErrorEnum::Failed) | None if silent => Some(gio::IOErrorEnum::HostUnreachable),
        other => other,
    }
}

/// Says a place is lost, once: a connection that dropped, or a mount that went away and was not
/// ours to unmount.
fn declare_lost(inner: &mut Inner, lost: &LostPlaces, place: Path) {
    if inner.connected.contains_key(&place)
        && !inner.leaving.contains(&place)
        && lost.under(&place).is_none()
    {
        lost.mark(&place);
        let at = Mtime::new(u64::try_from(glib::real_time() / 1000).unwrap_or(0));
        tracing::warn!("a network connection was lost");
        inner.send(ServerEvent::Lost { place, at });
    }
}

/// Answers a multiple-choice question about identity: `proceed` takes the choice that goes on
/// ("Log In Anyway", or the first, "Yes"), otherwise the one that declines, and marks the connect
/// declined. A refusal is a chosen answer, not an abort: GVfs's WebDAV backend went on to mount
/// the share after an aborted certificate question (seen in the VM, #833).
fn answer_question(
    op: &gio::MountOperation,
    choices: &[String],
    proceed: bool,
    declined: &Cell<bool>,
) {
    let index = if proceed {
        choices
            .iter()
            .position(|c| c == FIRST_USE_CHOICE)
            .unwrap_or(0)
    } else {
        declined.set(true);
        choices
            .iter()
            .position(|c| DECLINE_CHOICES.contains(&c.as_str()))
            .unwrap_or(choices.len().saturating_sub(1))
    };
    op.set_choice(i32::try_from(index).unwrap_or(0));
    op.reply(gio::MountOperationResult::Handled);
}

/// The answer GVfs offers for an SSH host key it has not seen before.
const FIRST_USE_CHOICE: &str = "Log In Anyway";
/// What GVfs calls the answer that declines.
const DECLINE_CHOICES: [&str; 3] = ["No", "Cancel Login", "Cancel"];

/// How often a connected place is asked whether it still answers, and how many answers in a row
/// must fail before it is `Lost`. GVfs keeps a mount whose server went away (the share stays
/// listed and every call fails), so the unmount signal alone never says so (seen in the VM, #784).
const PROBE_EVERY_SECONDS: u32 = 5;
const PROBE_FAILURES: u8 = 2;
/// How long one probe may take before it counts as a failure.
const PROBE_PATIENCE_SECONDS: u32 = 8;

/// Whether `error` from a probe says the server is not there, as opposed to a refusal of this one
/// question (cancelled, no permission, or not found).
fn server_gone(error: &glib::Error) -> bool {
    !matches!(
        error.kind::<gio::IOErrorEnum>(),
        Some(
            gio::IOErrorEnum::Cancelled
                | gio::IOErrorEnum::PermissionDenied
                | gio::IOErrorEnum::NotFound
        )
    )
}

/// Watches one connected place until it is lost, disconnected or forgotten.
fn probe(inner: Rc<RefCell<Inner>>, lost: LostPlaces, place: Path) {
    let file = crate::convert::file(&place);
    let failures = Rc::new(Cell::new(0u8));
    let busy = Rc::new(Cell::new(false));
    glib::timeout_add_seconds_local(PROBE_EVERY_SECONDS, move || {
        let watching = {
            let inner = inner.borrow();
            inner.connected.contains_key(&place)
                && !inner.leaving.contains(&place)
                && lost.under(&place).is_none()
        };
        if !watching {
            return glib::ControlFlow::Break;
        }
        if busy.replace(true) {
            return glib::ControlFlow::Continue;
        }
        let cancel = gio::Cancellable::new();
        let patience = cancel.clone();
        glib::timeout_add_seconds_local_once(PROBE_PATIENCE_SECONDS, move || patience.cancel());
        let (inner, lost, place, failures, busy, file) = (
            inner.clone(),
            lost.clone(),
            place.clone(),
            failures.clone(),
            busy.clone(),
            file.clone(),
        );
        file.clone().query_info_async(
            "standard::type",
            gio::FileQueryInfoFlags::NONE,
            glib::Priority::DEFAULT,
            Some(&cancel.clone()),
            move |result| {
                busy.set(false);
                // A probe that ran out of patience was cancelled by the timer above, which is a
                // failure; one that was cancelled for any other reason cannot be told apart, and
                // two in a row are needed anyway.
                let failed = match &result {
                    Ok(_) => false,
                    Err(e) => server_gone(e) || cancel.is_cancelled(),
                };
                if failed {
                    failures.set(failures.get().saturating_add(1));
                    if failures.get() >= PROBE_FAILURES {
                        declare_lost(&mut inner.borrow_mut(), &lost, place);
                    }
                } else {
                    failures.set(0);
                }
            },
        );
        glib::ControlFlow::Continue
    });
}

/// How long before `CONNECT_TIMEOUT` the mount is cancelled, so that the failure, which GVfs
/// delivers a moment after the cancel, still arrives inside it (20.5 s was measured without).
const CANCEL_EARLY: std::time::Duration = std::time::Duration::from_secs(2);

fn arm(cancel: gio::Cancellable, asking: Rc<Cell<bool>>, timed_out: Rc<Cell<bool>>) {
    glib::timeout_add_local_once(CONNECT_TIMEOUT.saturating_sub(CANCEL_EARLY), move || {
        if cancel.is_cancelled() {
            return;
        }
        if asking.get() {
            arm(cancel, asking, timed_out);
        } else {
            timed_out.set(true);
            cancel.cancel();
        }
    });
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

    fn trust(&mut self, id: ConnectId, answer: Trust) -> Result<(), FsError> {
        let mut inner = self.inner.borrow_mut();
        let pending = inner
            .pending
            .get(&id)
            .ok_or(FsError::NoSuchConnection(id))?;
        let (choices, question) = pending
            .trust
            .borrow_mut()
            .take()
            .ok_or(FsError::NoSuchConnection(id))?;
        pending.asking.set(false);
        let (op, declined) = (pending.op.clone(), pending.declined.clone());
        answer_question(&op, &choices, answer != Trust::No, &declined);
        if answer == Trust::Always {
            // Remembered by identity: the same fingerprint for this host is not asked again.
            // (For SSH, accepting also writes known_hosts, so `Once` cannot be told from
            // `Always` there; the fingerprint is only known for what the text shows.)
            if !question.fingerprint.is_empty() {
                inner.trusted.insert((question.host, question.fingerprint));
                inner.save();
            }
        }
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
                declare_lost(&mut inner.borrow_mut(), &lost, place);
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
    fn a_silent_smb_server_is_unreachable_not_refused() {
        use gio::IOErrorEnum as E;
        let said = "Failed to mount Windows share: Connection timed out";
        assert_eq!(
            reclassified(Some(E::Failed), said),
            Some(E::HostUnreachable)
        );
        assert_eq!(reclassified(None, said), Some(E::HostUnreachable));
        let refused = "Failed to mount Windows share: Connection refused";
        assert_eq!(reclassified(Some(E::Failed), refused), Some(E::Failed));
        assert_eq!(reclassified(Some(E::Cancelled), said), Some(E::Cancelled));
    }

    #[test]
    fn a_certificate_question_is_read_from_the_text_gvfs_shows() {
        let message = "Identity Verification Failed\n\n\tThe signing certificate authority is not known.\n\nCertificate information:\n\tIdentity: 10.0.2.2\n\tVerified by: 10.0.2.2\n\tExpires: 12/15/26\n\tFingerprint (SHA1): 40 34 6D B4\n\nAre you really sure you would like to continue?";
        let choices = vec!["Yes".to_owned(), "No".to_owned()];
        let q = trust_question("10.0.2.2", message, &choices);
        assert_eq!(q.kind, TrustKind::Certificate);
        assert_eq!(q.fingerprint, "40 34 6D B4");
        assert_eq!(q.signer, None, "signed by itself");
        assert_eq!(q.expires.as_deref(), Some("12/15/26"));
        assert!(!q.changed);
        let signed = message.replace("Verified by: 10.0.2.2", "Verified by: Some CA");
        assert_eq!(
            trust_question("h", &signed, &choices).signer.as_deref(),
            Some("Some CA")
        );
    }

    #[test]
    fn a_host_key_question_and_a_refused_one_are_read() {
        let choices = vec!["Log In Anyway".to_owned(), "Cancel Login".to_owned()];
        let unknown = "Identity Verification Failed\nVerifying the identity of \u{201c}10.0.2.2\u{201d} failed, this happens when you log in to a computer the first time.\n\nThe identity sent by the remote computer is \u{201c}???\u{201d}. If you want";
        let q = trust_question("10.0.2.2", unknown, &choices);
        assert_eq!(q.kind, TrustKind::HostKey);
        assert_eq!(q.fingerprint, "", "ssh did not say");
        let shown = unknown.replace("???", "SHA256:abc");
        assert_eq!(
            trust_question("h", &shown, &choices).fingerprint,
            "SHA256:abc"
        );
        assert!(identity_refused("Host key verification failed"));
        assert!(!identity_refused("Permission denied"));
    }

    #[test]
    fn identities_said_always_to_round_trip_through_the_state_file() {
        let mut trusted = BTreeSet::new();
        trusted.insert(("nas.local".to_owned(), "40 34 6D B4".to_owned()));
        let text = render_state(&[a("smb://nas.local/x")], &[]) + &render_trusted(&trusted);
        assert_eq!(parse_trusted(&text), trusted);
        assert_eq!(parse_state(&text).0.len(), 1);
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
