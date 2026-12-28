use groves_core::wire::SemVer;

/// Everything that can go wrong talking to Podman.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The socket does not exist: the user's `podman.socket` is not enabled.
    #[error("Podman's socket was not found at {0}; the user's podman.socket unit is not running")]
    NoSocket(String),
    /// Reading or writing the socket failed.
    #[error("talking to Podman failed: {0}")]
    Io(#[from] std::io::Error),
    /// Podman answered with an error status.
    #[error("Podman said {status}: {message}")]
    Api {
        /// HTTP status.
        status: u16,
        /// Podman's message.
        message: String,
    },
    /// Podman closed or refused the connection before sending any reply (a socket-activated
    /// service that is still starting does this). Nothing of a reply was seen, so the request
    /// may or may not have been carried out: only a call that is safe to repeat, or one whose
    /// effect can be checked, is tried again.
    #[error("Podman closed the connection without answering")]
    NoResponse,
    /// The reply was not HTTP or not the shape expected.
    #[error("Podman's reply could not be read: {0}")]
    Protocol(String),
    /// The reply body was not the expected JSON.
    #[error("Podman's reply was not understood: {0}")]
    Decode(#[from] serde_json::Error),
    /// Podman is older than the oldest version Groves supports.
    #[error("Podman {found} is older than the oldest supported version, {needed}")]
    TooOld {
        /// What the socket reported.
        found: String,
        /// The minimum.
        needed: String,
    },
    /// An operation that streams was stopped by its caller.
    #[error("stopped")]
    Stopped,
}

impl Error {
    /// A 404 from Podman (no such container, image or exec).
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::Api { status: 404, .. })
    }

    pub(crate) fn too_old(found: &str, needed: SemVer) -> Self {
        Self::TooOld {
            found: found.to_owned(),
            needed: format!("{}.{}", needed.major, needed.minor),
        }
    }
}
