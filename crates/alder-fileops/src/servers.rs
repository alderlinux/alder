//! Network places (#783): connect to an address, list what is connected, found and bookmarked,
//! and say in plain values what went wrong. "Shared by you" is not part of this (#584).
//!
//! # The contract
//!
//! - [`ServerAddress::parse`] is the edge: it accepts exactly the five forms the Connect dialog
//!   lists (`smb://`, `sftp://`, `https://` for WebDAV, `nfs://` and `ftp://`, from
//!   `design/mockups/src/files2.js`) and refuses anything else with an [`AddressError`] that says
//!   which part is wrong. Everything after it takes the type.
//! - [`Servers::connect`] starts a connection and returns a [`ConnectId`]; **it reports by
//!   event** ([`ServerEvent`]): `NeedsCredentials`, answered with [`Servers::answer`]; then
//!   `Connected { place }`, a [`Path`] the [`Tree`](crate::Tree) port can list; or
//!   `Failed(`[`ConnectError`]`)`. Every connect ends in exactly one of `Connected`, `Failed` or
//!   a `Failed(Cancelled)` (F17). Waiting for the person's answer is not "unanswered": the
//!   caller answers or cancels.
//! - A server that cannot prove who it is (an SSH host key seen for the first time or changed, a
//!   TLS certificate the system does not trust) is a `NeedsTrust` before anything else, answered
//!   with [`Servers::trust`] (`Once`, `Always`, `No`; `No` ends as `Failed(NotTrusted)`). With
//!   nobody subscribed the defaults apply (see [`Servers::trust`]).
//! - A server that does not answer is `Failed(Unreachable)` **within [`CONNECT_TIMEOUT`] (20
//!   seconds)**, whatever else is going on. Wrong credentials ask again, up to three times, and
//!   then fail as `WrongCredentials`: never as `Unreachable`.
//! - The password goes to the keyring through the adapter (what `keep` says) and never into a
//!   file Alder writes, a log, or a `Debug` ([`Secret`] shows nothing).
//! - A connection that drops is `Lost { place, at }`. Listing below the place then answers
//!   [`FsError::Disconnected`], so the app can keep the listing it has, dimmed. [`Servers::reconnect`]
//!   is `connect` with what is remembered, and ends as any connect does.
//!
//! # A job writing to a place that is lost
//!
//! The job machine (#323) has no pause: a write that fails is that entry's failure, the job goes
//! on, and nothing is lost (F5). It does not wait for `Connected`. That pause and resume does not
//! exist yet; it is filed as its own issue, not added here.

use std::fmt;
use std::time::Duration;

use crate::devices::Secret;
use crate::events::Feed;
use crate::{FsError, Mtime, Path};

/// How long a server may stay silent before the connect fails as [`ConnectError::Unreachable`].
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

/// How many recent addresses [`Servers::recent`] keeps.
pub const RECENT_LIMIT: usize = 8;

/// How many times wrong credentials ask again before the connect fails.
pub const CREDENTIAL_TRIES: u8 = 3;

/// The five forms of the Connect dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Scheme {
    Smb,
    Sftp,
    /// `https://`, WebDAV.
    Https,
    Nfs,
    Ftp,
}

impl Scheme {
    pub const ALL: [Scheme; 5] = [
        Scheme::Smb,
        Scheme::Sftp,
        Scheme::Https,
        Scheme::Nfs,
        Scheme::Ftp,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Scheme::Smb => "smb",
            Scheme::Sftp => "sftp",
            Scheme::Https => "https",
            Scheme::Nfs => "nfs",
            Scheme::Ftp => "ftp",
        }
    }
}

/// Which part of an address is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddressError {
    Empty,
    /// No `scheme://` at all.
    NoScheme,
    /// A scheme the dialog does not list; the text is what was given.
    UnknownScheme(String),
    NoHost,
    /// The host has a character a name or an address cannot.
    BadHost,
    BadPort,
    /// A password in the address: refused, so it cannot end up in a bookmark or a log.
    HasPassword,
    /// A control character anywhere.
    BadCharacter,
}

impl fmt::Display for AddressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            AddressError::Empty => "the address is empty",
            AddressError::NoScheme => "the address does not start with smb://, sftp://, https://, nfs:// or ftp://",
            AddressError::UnknownScheme(_) => "that kind of address is not supported: use smb://, sftp://, https://, nfs:// or ftp://",
            AddressError::NoHost => "the address has no server name",
            AddressError::BadHost => "the server name has a character it cannot have",
            AddressError::BadPort => "the port is not a number from 1 to 65535",
            AddressError::HasPassword => "put the password in the box that asks for it, not in the address",
            AddressError::BadCharacter => "the address has a character it cannot have",
        })
    }
}

impl std::error::Error for AddressError {}

/// A server's address, parsed: `scheme://[user@]host[:port][/path]`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ServerAddress {
    scheme: Scheme,
    user: Option<String>,
    host: String,
    port: Option<u16>,
    path: String,
}

impl ServerAddress {
    /// Parses what a person typed. The scheme and host are lower-cased; an empty path is `/`.
    pub fn parse(text: &str) -> Result<ServerAddress, AddressError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(AddressError::Empty);
        }
        if text.chars().any(char::is_control) {
            return Err(AddressError::BadCharacter);
        }
        let Some((scheme, rest)) = text.split_once("://") else {
            return Err(AddressError::NoScheme);
        };
        let scheme = match scheme.to_ascii_lowercase().as_str() {
            "smb" => Scheme::Smb,
            "sftp" => Scheme::Sftp,
            "https" => Scheme::Https,
            "nfs" => Scheme::Nfs,
            "ftp" => Scheme::Ftp,
            _ => return Err(AddressError::UnknownScheme(scheme.to_owned())),
        };
        let (authority, path) = match rest.find('/') {
            Some(i) => rest.split_at(i),
            None => (rest, "/"),
        };
        let (user, hostport) = match authority.rsplit_once('@') {
            Some((user, hostport)) => (Some(user), hostport),
            None => (None, authority),
        };
        let user = match user {
            Some(u) if u.contains(':') => return Err(AddressError::HasPassword),
            Some("") | None => None,
            Some(u) => Some(u.to_owned()),
        };
        let (host, port) = match hostport.rsplit_once(':') {
            Some((host, port)) if !host.ends_with(']') || host.starts_with('[') => {
                let port: u16 = port.parse().ok().ok_or(AddressError::BadPort)?;
                if port == 0 {
                    return Err(AddressError::BadPort);
                }
                (host, Some(port))
            }
            _ => (hostport, None),
        };
        if host.is_empty() {
            return Err(AddressError::NoHost);
        }
        let bracketed = host.starts_with('[') && host.ends_with(']');
        if !bracketed
            && !host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            return Err(AddressError::BadHost);
        }
        Ok(ServerAddress {
            scheme,
            user,
            host: host.to_ascii_lowercase(),
            port,
            path: path.to_owned(),
        })
    }

    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> Option<u16> {
        self.port
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    /// The user part, if the address has one. Not for logs: use [`ServerAddress::redacted`].
    pub fn user(&self) -> Option<&str> {
        self.user.as_deref()
    }

    /// The address without its user part: what a log may say.
    pub fn redacted(&self) -> String {
        let port = self.port.map(|p| format!(":{p}")).unwrap_or_default();
        format!(
            "{}://{}{}{}",
            self.scheme.as_str(),
            self.host,
            port,
            self.path
        )
    }
}

impl fmt::Display for ServerAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let user = self
            .user
            .as_ref()
            .map(|u| format!("{u}@"))
            .unwrap_or_default();
        let port = self.port.map(|p| format!(":{p}")).unwrap_or_default();
        write!(
            f,
            "{}://{}{}{}{}",
            self.scheme.as_str(),
            user,
            self.host,
            port,
            self.path
        )
    }
}

/// Identity of one connection attempt, and of its events.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConnectId(u64);

impl ConnectId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// What the server asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AskFor {
    pub user: bool,
    pub domain: bool,
    pub password: bool,
}

/// What a person typed in answer. The password is a [`Secret`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credentials {
    pub user: String,
    pub domain: Option<String>,
    pub password: Secret,
}

/// How long the keyring keeps an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    Never,
    /// Until the person logs out.
    Session,
    Forever,
}

/// Why a connection did not happen, as the pages tell them apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectError {
    /// Nothing answered: what was tried and for how long (at most [`CONNECT_TIMEOUT`]).
    Unreachable {
        tried: ServerAddress,
        after: Duration,
    },
    /// The server answered and did not accept the credentials, after the last try.
    WrongCredentials,
    /// The server answered and said no.
    Refused,
    /// The server speaks something this system does not.
    NotSupported,
    /// The server could not show who it is: a TLS certificate the system does not trust (a
    /// self-signed WebDAV server), or an SSH host key that is not the one remembered. An SSH
    /// host key seen for the first time is accepted and remembered, as `ssh -o
    /// StrictHostKeyChecking=accept-new` does; asking about it is the Connect dialog's to design.
    NotTrusted,
    Cancelled,
}

/// What a server vouches for itself with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustKind {
    /// An SSH host key (SFTP).
    HostKey,
    /// A TLS certificate the system does not trust (WebDAV over https, FTP over TLS).
    Certificate,
}

/// What the person is asked about a server's identity (the drawn Connect dialog, #851).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrustQuestion {
    pub kind: TrustKind,
    /// The server as the person typed it.
    pub host: String,
    /// The fingerprint as the server shows it, to be compared by eye.
    pub fingerprint: String,
    /// Who signed a certificate (none for a host key, or a self-signed certificate).
    pub signer: Option<String>,
    /// When a certificate expires, as a date (none for a host key).
    pub expires: Option<String>,
    /// Set when Alder has seen this server before with another identity: the dangerous case.
    /// The GIO adapter never sets it: ssh refuses a changed host key before GVfs can ask, so that
    /// connect ends as `NotTrusted` with no question.
    pub changed: bool,
}

/// The answer to a [`ServerEvent::NeedsTrust`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    /// For this connection only.
    Once,
    /// Remember the identity; the next connect to this server does not ask.
    Always,
    /// Do not connect: the connect ends as [`ConnectError::NotTrusted`].
    No,
}

/// Where a server comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerKind {
    Connected {
        place: Path,
    },
    /// Discovered on this network.
    Found,
    Bookmarked,
}

/// One row of the Network page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    pub address: ServerAddress,
    pub kind: ServerKind,
    /// Whether it is bookmarked (a connected server may be too).
    pub bookmarked: bool,
    /// Whether it answers now.
    pub reachable: bool,
}

/// What a subscription reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerEvent {
    /// A server appeared on this network.
    Found(Server),
    /// A server left it.
    Gone(ServerAddress),
    /// A connect needs the person's answer; `again` is set when the last one was wrong.
    NeedsCredentials {
        id: ConnectId,
        realm: String,
        ask_for: AskFor,
        again: bool,
    },
    /// A connect needs the person to vouch for the server's identity (an SSH host key seen for
    /// the first time or changed, a certificate the system does not trust), answered with
    /// [`Servers::trust`]. It comes before any `NeedsCredentials`. Nothing is sent to a server
    /// until it is answered, and the 20 seconds do not run while it waits.
    NeedsTrust {
        id: ConnectId,
        question: TrustQuestion,
    },
    Connected {
        id: ConnectId,
        place: Path,
    },
    Failed {
        id: ConnectId,
        error: ConnectError,
    },
    /// Disconnected on purpose ([`Servers::disconnect`]).
    Disconnected {
        place: Path,
    },
    /// The connection dropped. Listing below `place` answers [`FsError::Disconnected`].
    Lost {
        place: Path,
        at: Mtime,
    },
}

/// Network places. See the [module](self) documentation.
pub trait Servers {
    /// Starts connecting; the outcome is an event. With `remember`, the server is bookmarked once
    /// it has connected.
    fn connect(&mut self, address: &ServerAddress, remember: bool) -> Result<ConnectId, FsError>;

    /// Answers a `NeedsCredentials`. [`FsError::NoSuchConnection`] if `id` is not waiting.
    fn answer(
        &mut self,
        id: ConnectId,
        credentials: Credentials,
        keep: Keep,
    ) -> Result<(), FsError>;

    /// Answers a `NeedsTrust`. [`FsError::NoSuchConnection`] if `id` is not waiting for one.
    ///
    /// With nobody subscribed there is nobody to ask, and the defaults apply: a host key seen
    /// for the first time is accepted and remembered (as `ssh -o StrictHostKeyChecking=accept-new`
    /// does); a changed host key and an untrusted certificate end as
    /// [`ConnectError::NotTrusted`].
    fn trust(&mut self, id: ConnectId, answer: Trust) -> Result<(), FsError>;

    /// Gives up on a connect that has not ended: it ends as `Failed(Cancelled)`.
    fn cancel(&mut self, id: ConnectId) -> Result<(), FsError>;

    /// What is connected, found and bookmarked, connected first, then by name.
    fn servers(&self) -> Result<Vec<Server>, FsError>;

    fn bookmark(&mut self, address: &ServerAddress) -> Result<(), FsError>;

    /// Removes a bookmark (and the remembered credentials). Does not disconnect.
    fn forget(&mut self, address: &ServerAddress) -> Result<(), FsError>;

    /// Ends a connection. [`FsError::NotFound`] for a place that is not connected.
    fn disconnect(&mut self, place: &Path) -> Result<(), FsError>;

    /// `connect` to the place's server with what is remembered (after `Lost`, or after a restart).
    fn reconnect(&mut self, place: &Path) -> Result<ConnectId, FsError>;

    /// The addresses connected to successfully, newest first, at most [`RECENT_LIMIT`].
    fn recent(&self) -> Result<Vec<ServerAddress>, FsError>;

    fn subscribe(&mut self) -> Result<Feed<ServerEvent>, FsError>;
}
