//! `MemFs`'s network (#783): servers that answer, ask for a password, refuse or stay silent, and
//! connections that drop, scripted from a test with a clock of their own.
//!
//! The network has its own fake time: it moves only when [`MemFs::advance`] says so, so "within
//! 20 seconds" is a statement about that clock and a test never sleeps. A connected server's
//! files appear under its place (`/run/user/1000/gvfs/<scheme>:host=<host>`). A lost connection
//! keeps its files where they are, and every call below its place answers
//! [`FsError::Disconnected`] until it is reconnected.

use std::collections::BTreeMap;
use std::time::Duration;

use super::{BuildError, FileSpec, MemFs, MemFsBuilder};
use crate::events::Feed;
use crate::servers::{
    AskFor, CONNECT_TIMEOUT, CREDENTIAL_TRIES, ConnectError, ConnectId, Credentials, Keep,
    RECENT_LIMIT, Server, ServerAddress, ServerEvent, ServerKind, Servers, Trust, TrustKind,
    TrustQuestion,
};
use crate::{FsError, Mtime, Path};

/// A server on the fake network.
#[derive(Clone, Debug)]
pub struct ServerSpec {
    name: String,
    address: ServerAddress,
    files: Vec<(String, FileSpec)>,
    online: bool,
    found: bool,
    credentials: Option<(String, String)>,
    refuses: bool,
    not_supported: bool,
    identity: Option<(TrustKind, String)>,
}

impl ServerSpec {
    /// A server that answers, needs no password and has no files. `address` must parse.
    pub fn new(name: &str, address: &str) -> Result<ServerSpec, crate::AddressError> {
        Ok(ServerSpec {
            name: name.to_owned(),
            address: ServerAddress::parse(address)?,
            files: Vec::new(),
            online: true,
            found: false,
            credentials: None,
            refuses: false,
            not_supported: false,
            identity: None,
        })
    }

    /// A file below the server's place (`path` relative to it).
    pub fn file(mut self, path: &str, spec: FileSpec) -> ServerSpec {
        self.files.push((path.to_owned(), spec));
        self
    }

    /// Asks for this user and password.
    pub fn requires(mut self, user: &str, password: &str) -> ServerSpec {
        self.credentials = Some((user.to_owned(), password.to_owned()));
        self
    }

    /// Switched off: a connect to it is not answered.
    pub fn offline(mut self) -> ServerSpec {
        self.online = false;
        self
    }

    /// Discovered on this network.
    pub fn found(mut self) -> ServerSpec {
        self.found = true;
        self
    }

    pub fn refusing(mut self) -> ServerSpec {
        self.refuses = true;
        self
    }

    /// The server shows this identity (an SSH host key, or a certificate the system does not
    /// trust): the first connect asks, and so does one after it changed.
    pub fn vouched_by(mut self, kind: TrustKind, fingerprint: &str) -> ServerSpec {
        self.identity = Some((kind, fingerprint.to_owned()));
        self
    }

    pub fn not_supported(mut self) -> ServerSpec {
        self.not_supported = true;
        self
    }
}

#[derive(Clone, Debug)]
enum Phase {
    /// Nothing has answered yet; fails at `deadline`.
    Silent {
        deadline: Duration,
    },
    Asking {
        tries: u8,
    },
    /// Waiting for [`Servers::trust`]; no clock runs.
    Trusting,
}

#[derive(Clone, Debug)]
struct Attempt {
    id: ConnectId,
    address: ServerAddress,
    remember: bool,
    phase: Phase,
}

#[derive(Clone, Debug)]
struct Conn {
    place: Path,
    address: ServerAddress,
    lost: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Net {
    now: Duration,
    offers: Vec<ServerSpec>,
    attempts: Vec<Attempt>,
    conns: Vec<Conn>,
    bookmarks: Vec<ServerAddress>,
    recents: Vec<ServerAddress>,
    remembered: BTreeMap<String, Credentials>,
    /// The identities the person said `Always` to, by server.
    trusted: BTreeMap<String, String>,
    feeds: Vec<crate::events::Sender<ServerEvent>>,
    next: u64,
}

/// The same server whatever the path: scheme, host and port.
fn same_server(a: &ServerAddress, b: &ServerAddress) -> bool {
    a.scheme() == b.scheme() && a.host() == b.host() && a.port() == b.port()
}

fn key(a: &ServerAddress) -> String {
    let port = a.port().map(|p| format!(":{p}")).unwrap_or_default();
    format!("{}://{}{}", a.scheme().as_str(), a.host(), port)
}

fn place_of(a: &ServerAddress) -> Result<Path, FsError> {
    Path::parse(&format!(
        "/run/user/1000/gvfs/{}:host={}",
        a.scheme().as_str(),
        a.host()
    ))
    .ok()
    .ok_or(FsError::Io)
}

/// A fixture that cannot be laid out is an I/O failure to the caller of the port.
fn io(error: BuildError) -> FsError {
    match error {
        BuildError::BadPath(_)
        | BuildError::Conflict(_)
        | BuildError::Missing(_)
        | BuildError::Exhausted => FsError::Io,
    }
}

impl Net {
    fn offer(&self, address: &ServerAddress) -> Option<&ServerSpec> {
        self.offers
            .iter()
            .find(|o| same_server(&o.address, address))
    }

    fn send(&mut self, event: ServerEvent) {
        self.feeds.retain(|f| f.send(event.clone()));
    }

    fn server_row(&self, offer: &ServerSpec, kind: ServerKind) -> Server {
        Server {
            name: offer.name.clone(),
            address: offer.address.clone(),
            kind,
            bookmarked: self
                .bookmarks
                .iter()
                .any(|b| same_server(b, &offer.address)),
            reachable: offer.online,
        }
    }
}

impl MemFs {
    /// Refuses a path below a lost connection: [`FsError::Disconnected`].
    pub(super) fn guard(&self, path: &Path) -> Result<(), FsError> {
        match self
            .net
            .conns
            .iter()
            .find(|c| c.lost && path.starts_with(&c.place))
        {
            Some(conn) => Err(FsError::Disconnected(conn.place.clone())),
            None => Ok(()),
        }
    }

    /// Script: a server comes onto the network (found when its spec says so).
    pub fn offer_server(&mut self, spec: ServerSpec) {
        let found = spec.found;
        self.net
            .offers
            .retain(|o| !same_server(&o.address, &spec.address));
        self.net.offers.push(spec.clone());
        if found {
            let row = self.net.server_row(&spec, ServerKind::Found);
            self.net.send(ServerEvent::Found(row));
        }
    }

    /// Script: the server at `address` now shows this identity (its host key changed, or it
    /// got a certificate the system does not trust).
    pub fn set_identity(&mut self, address: &ServerAddress, kind: TrustKind, fingerprint: &str) {
        for o in &mut self.net.offers {
            if same_server(&o.address, address) {
                o.identity = Some((kind, fingerprint.to_owned()));
            }
        }
    }

    /// Whether a connect is waiting for [`Servers::trust`].
    pub fn trust_waiting(&self, id: ConnectId) -> bool {
        self.net
            .attempts
            .iter()
            .any(|a| a.id == id && matches!(a.phase, Phase::Trusting))
    }

    /// Script: a server is switched on or off. It is not announced; a connect finds out.
    pub fn set_server_online(&mut self, address: &ServerAddress, online: bool) {
        for o in &mut self.net.offers {
            if same_server(&o.address, address) {
                o.online = online;
            }
        }
    }

    /// Script: discovery stops seeing a server.
    pub fn announce_gone(&mut self, address: &ServerAddress) {
        for o in &mut self.net.offers {
            if same_server(&o.address, address) {
                o.found = false;
            }
        }
        self.net.send(ServerEvent::Gone(address.clone()));
    }

    /// Script: the network's clock moves on; a connect that was not answered for
    /// [`CONNECT_TIMEOUT`] fails as `Unreachable` at that moment.
    pub fn advance(&mut self, by: Duration) {
        self.net.now = self.net.now.saturating_add(by);
        let now = self.net.now;
        let (due, waiting): (Vec<Attempt>, Vec<Attempt>) = std::mem::take(&mut self.net.attempts)
            .into_iter()
            .partition(|a| matches!(a.phase, Phase::Silent { deadline } if deadline <= now));
        self.net.attempts = waiting;
        for attempt in due {
            self.net.send(ServerEvent::Failed {
                id: attempt.id,
                error: ConnectError::Unreachable {
                    tried: attempt.address.clone(),
                    after: CONNECT_TIMEOUT,
                },
            });
        }
    }

    /// The network's clock.
    pub fn net_now(&self) -> Duration {
        self.net.now
    }

    /// Script: the connection at `place` drops. It says `Lost`; everything below it answers
    /// `Disconnected` until [`Servers::reconnect`].
    pub fn drop_connection(&mut self, place: &Path) -> Result<(), FsError> {
        let at = Mtime::new(u64::try_from(self.net.now.as_millis()).unwrap_or(u64::MAX));
        let conn = self
            .net
            .conns
            .iter_mut()
            .find(|c| &c.place == place)
            .ok_or_else(|| FsError::NotFound(place.clone()))?;
        if !conn.lost {
            conn.lost = true;
            let place = conn.place.clone();
            self.net.send(ServerEvent::Lost { place, at });
        }
        Ok(())
    }

    fn next_connect(&mut self) -> Result<ConnectId, FsError> {
        self.net.next = self.net.next.checked_add(1).ok_or(FsError::Io)?;
        Ok(ConnectId::new(self.net.next))
    }

    fn net_connected(&mut self, attempt: &Attempt) -> Result<(), FsError> {
        let place = place_of(&attempt.address)?;
        let offer = self.net.offer(&attempt.address).cloned();
        if !self.net.conns.iter().any(|c| c.place == place) {
            MemFsBuilder::ensure_folder(self, &place).map_err(io)?;
            if let Some(offer) = offer {
                for (rel, file) in offer.files {
                    let path = Path::parse(&format!("{place}/{rel}"))
                        .ok()
                        .ok_or(FsError::Io)?;
                    let mut dirs = Vec::new();
                    let mut at = path.parent();
                    while let Some(dir) = at {
                        if dir.is_below(&place) {
                            dirs.push(dir.clone());
                        }
                        at = dir.parent();
                    }
                    for dir in dirs.into_iter().rev() {
                        MemFsBuilder::ensure_folder(self, &dir).map_err(io)?;
                    }
                    MemFsBuilder::put_file(self, &path, file).map_err(io)?;
                }
            }
            self.net.conns.push(Conn {
                place: place.clone(),
                address: attempt.address.clone(),
                lost: false,
            });
        }
        for conn in &mut self.net.conns {
            if conn.place == place {
                conn.lost = false;
            }
        }
        self.net
            .recents
            .retain(|a| !same_server(a, &attempt.address));
        self.net.recents.insert(0, attempt.address.clone());
        self.net.recents.truncate(RECENT_LIMIT);
        if attempt.remember
            && !self
                .net
                .bookmarks
                .iter()
                .any(|b| same_server(b, &attempt.address))
        {
            self.net.bookmarks.push(attempt.address.clone());
        }
        self.net.send(ServerEvent::Connected {
            id: attempt.id,
            place,
        });
        Ok(())
    }

    fn check_credentials(&self, address: &ServerAddress, given: &Credentials) -> bool {
        match self.net.offer(address).and_then(|o| o.credentials.as_ref()) {
            Some((user, password)) => *user == given.user && *password == given.password.expose(),
            None => true,
        }
    }

    fn begin(&mut self, address: &ServerAddress, remember: bool) -> Result<ConnectId, FsError> {
        let id = self.next_connect()?;
        let started = self.net.now;
        let attempt = Attempt {
            id,
            address: address.clone(),
            remember,
            phase: Phase::Silent {
                deadline: started.saturating_add(CONNECT_TIMEOUT),
            },
        };
        let Some(offer) = self.net.offer(address).cloned().filter(|o| o.online) else {
            self.net.attempts.push(attempt);
            return Ok(id);
        };
        if offer.refuses {
            self.net.send(ServerEvent::Failed {
                id,
                error: ConnectError::Refused,
            });
        } else if offer.not_supported {
            self.net.send(ServerEvent::Failed {
                id,
                error: ConnectError::NotSupported,
            });
        } else if let Some(question) = self.unproven(address, &offer) {
            let first_use = question.kind == TrustKind::HostKey && !question.changed;
            let mut attempt = attempt;
            attempt.phase = Phase::Trusting;
            self.net.attempts.push(attempt);
            self.net.send(ServerEvent::NeedsTrust { id, question });
            if self.net.feeds.is_empty() {
                // Nobody to ask: a first-seen host key is accepted and remembered, anything else
                // is declined.
                self.trust(id, if first_use { Trust::Always } else { Trust::No })?;
            }
        } else {
            self.continue_connect(attempt, &offer)?;
        }
        Ok(id)
    }
}

impl MemFs {
    /// The question to ask about a server's identity, if it shows one that is not trusted yet.
    fn unproven(&self, address: &ServerAddress, offer: &ServerSpec) -> Option<TrustQuestion> {
        let (kind, fingerprint) = offer.identity.clone()?;
        let known = self.net.trusted.get(&key(address));
        if known == Some(&fingerprint) {
            return None;
        }
        Some(TrustQuestion {
            kind,
            host: address.host().to_owned(),
            fingerprint,
            signer: (kind == TrustKind::Certificate).then(|| "Some Authority".to_owned()),
            expires: (kind == TrustKind::Certificate).then(|| "2027-01-01".to_owned()),
            changed: known.is_some(),
        })
    }

    /// What follows once the server's identity is settled: its password, or the connection.
    fn continue_connect(&mut self, attempt: Attempt, offer: &ServerSpec) -> Result<(), FsError> {
        let (id, address) = (attempt.id, attempt.address.clone());
        if offer.credentials.is_some() {
            let known = self.net.remembered.get(&key(&address)).cloned();
            match known {
                Some(creds) if self.check_credentials(&address, &creds) => {
                    self.net_connected(&attempt)?;
                }
                Some(_) | None => {
                    let mut attempt = attempt;
                    attempt.phase = Phase::Asking { tries: 0 };
                    self.net.send(ServerEvent::NeedsCredentials {
                        id,
                        realm: address.host().to_owned(),
                        ask_for: AskFor {
                            user: address.user().is_none(),
                            domain: false,
                            password: true,
                        },
                        again: false,
                    });
                    self.net.attempts.push(attempt);
                }
            }
            Ok(())
        } else {
            self.net_connected(&attempt)
        }
    }
}

impl MemFsBuilder {
    /// A server on the fake network.
    pub fn server(self, spec: ServerSpec) -> Self {
        self.step(|fs| {
            fs.offer_server(spec);
            Ok(())
        })
    }
}

impl Servers for MemFs {
    fn connect(&mut self, address: &ServerAddress, remember: bool) -> Result<ConnectId, FsError> {
        self.begin(address, remember)
    }

    fn answer(
        &mut self,
        id: ConnectId,
        credentials: Credentials,
        keep: Keep,
    ) -> Result<(), FsError> {
        let idx = self
            .net
            .attempts
            .iter()
            .position(|a| a.id == id && matches!(a.phase, Phase::Asking { .. }))
            .ok_or(FsError::NoSuchConnection(id))?;
        let attempt = self.net.attempts.remove(idx);
        if self.check_credentials(&attempt.address, &credentials) {
            if keep != Keep::Never {
                self.net
                    .remembered
                    .insert(key(&attempt.address), credentials);
            }
            return self.net_connected(&attempt);
        }
        let tries = match attempt.phase {
            Phase::Asking { tries } => tries.saturating_add(1),
            Phase::Silent { .. } | Phase::Trusting => 1,
        };
        if tries >= CREDENTIAL_TRIES {
            self.net.send(ServerEvent::Failed {
                id,
                error: ConnectError::WrongCredentials,
            });
        } else {
            let again = Attempt {
                phase: Phase::Asking { tries },
                ..attempt
            };
            self.net.send(ServerEvent::NeedsCredentials {
                id,
                realm: again.address.host().to_owned(),
                ask_for: AskFor {
                    user: again.address.user().is_none(),
                    domain: false,
                    password: true,
                },
                again: true,
            });
            self.net.attempts.push(again);
        }
        Ok(())
    }

    fn trust(&mut self, id: ConnectId, answer: Trust) -> Result<(), FsError> {
        let idx = self
            .net
            .attempts
            .iter()
            .position(|a| a.id == id && matches!(a.phase, Phase::Trusting))
            .ok_or(FsError::NoSuchConnection(id))?;
        let attempt = self.net.attempts.remove(idx);
        let offer = self
            .net
            .offer(&attempt.address)
            .cloned()
            .filter(|o| o.online);
        let Some(offer) = offer else {
            self.net.send(ServerEvent::Failed {
                id,
                error: ConnectError::Refused,
            });
            return Ok(());
        };
        match answer {
            Trust::No => {
                self.net.send(ServerEvent::Failed {
                    id,
                    error: ConnectError::NotTrusted,
                });
                Ok(())
            }
            Trust::Once | Trust::Always => {
                if let (Trust::Always, Some((_, fingerprint))) = (answer, &offer.identity) {
                    self.net
                        .trusted
                        .insert(key(&attempt.address), fingerprint.clone());
                }
                self.continue_connect(attempt, &offer)
            }
        }
    }

    fn cancel(&mut self, id: ConnectId) -> Result<(), FsError> {
        let idx = self
            .net
            .attempts
            .iter()
            .position(|a| a.id == id)
            .ok_or(FsError::NoSuchConnection(id))?;
        self.net.attempts.remove(idx);
        self.net.send(ServerEvent::Failed {
            id,
            error: ConnectError::Cancelled,
        });
        Ok(())
    }

    fn servers(&self) -> Result<Vec<Server>, FsError> {
        let mut rows = Vec::new();
        for conn in &self.net.conns {
            let name = self
                .net
                .offer(&conn.address)
                .map_or_else(|| conn.address.host().to_owned(), |o| o.name.clone());
            rows.push(Server {
                name,
                address: conn.address.clone(),
                kind: ServerKind::Connected {
                    place: conn.place.clone(),
                },
                bookmarked: self
                    .net
                    .bookmarks
                    .iter()
                    .any(|b| same_server(b, &conn.address)),
                reachable: !conn.lost && self.net.offer(&conn.address).is_none_or(|o| o.online),
            });
        }
        let connected =
            |a: &ServerAddress| self.net.conns.iter().any(|c| same_server(&c.address, a));
        let mut others: Vec<Server> = Vec::new();
        for offer in self
            .net
            .offers
            .iter()
            .filter(|o| o.found && !connected(&o.address))
        {
            others.push(self.net.server_row(offer, ServerKind::Found));
        }
        for address in &self.net.bookmarks {
            if connected(address) || others.iter().any(|s| same_server(&s.address, address)) {
                continue;
            }
            let (name, reachable) = match self.net.offer(address) {
                Some(o) => (o.name.clone(), o.online),
                None => (address.host().to_owned(), false),
            };
            others.push(Server {
                name,
                address: address.clone(),
                kind: ServerKind::Bookmarked,
                bookmarked: true,
                reachable,
            });
        }
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        others.sort_by(|a, b| a.name.cmp(&b.name));
        rows.extend(others);
        Ok(rows)
    }

    fn bookmark(&mut self, address: &ServerAddress) -> Result<(), FsError> {
        if !self.net.bookmarks.iter().any(|b| same_server(b, address)) {
            self.net.bookmarks.push(address.clone());
        }
        Ok(())
    }

    fn forget(&mut self, address: &ServerAddress) -> Result<(), FsError> {
        self.net.bookmarks.retain(|b| !same_server(b, address));
        self.net.remembered.remove(&key(address));
        Ok(())
    }

    fn disconnect(&mut self, place: &Path) -> Result<(), FsError> {
        let idx = self
            .net
            .conns
            .iter()
            .position(|c| &c.place == place)
            .ok_or_else(|| FsError::NotFound(place.clone()))?;
        self.net.conns.remove(idx);
        let below: Vec<Path> = self
            .nodes
            .keys()
            .filter(|p| p.starts_with(place))
            .cloned()
            .collect();
        for path in below {
            self.nodes.remove(&path);
        }
        self.net.send(ServerEvent::Disconnected {
            place: place.clone(),
        });
        Ok(())
    }

    fn reconnect(&mut self, place: &Path) -> Result<ConnectId, FsError> {
        let address = self
            .net
            .conns
            .iter()
            .find(|c| &c.place == place)
            .map(|c| c.address.clone())
            .ok_or_else(|| FsError::NotFound(place.clone()))?;
        self.begin(&address, false)
    }

    fn recent(&self) -> Result<Vec<ServerAddress>, FsError> {
        Ok(self.net.recents.clone())
    }

    fn subscribe(&mut self) -> Result<Feed<ServerEvent>, FsError> {
        let (sender, feed) = Feed::channel();
        self.net.feeds.push(sender);
        Ok(feed)
    }
}
