//! Alder's logging: `tracing`, to the systemd journal, in every binary.
//!
//! A binary calls [`init`] once, first thing in `main`, with its application id, then uses
//! `tracing::{error, warn, info, debug}` and nothing else (no `println!`, `eprintln!` or `dbg!`:
//! `cargo xtask logging` reports them). Rings 0 and 1 do not log and do not depend on `tracing`;
//! they return values and typed errors, and ring 2 and ring 4 log them.
//!
//! ```no_run
//! # use alder_domain::AppId;
//! let id = AppId::new("dev.alderlinux.Notifyd");
//! let _ = alder_log::init(&id);
//! tracing::info!(bus = "session", "owns org.freedesktop.Notifications");
//! ```
//!
//! # Reading a log
//!
//! The journal identifier is the application id, so `journalctl --user -t dev.alderlinux.Notifyd -f`
//! follows one app. Structured fields are journal fields (`F` plus the name in capitals), so
//! `journalctl --user -t ... -o json` shows them. `ALDER_LOG` sets the filter in `tracing`'s
//! directive syntax (`ALDER_LOG=debug`, `ALDER_LOG=warn,alder_notifyd=debug`); it defaults to
//! `info`. A bad directive is ignored (the default stands) and says so, once.
//!
//! # Without a journal
//!
//! In a test, a container or a nested session there is no journal socket. [`init`] then writes to
//! standard error, says so once (a `warn` line), and reports [`Sink::Stderr`].
//!
//! # Levels
//!
//! - `error`: the user lost something, or a service Alder needs is gone.
//! - `warn`: degraded; carried on without something (a setting unreadable, a fallback taken).
//! - `info`: lifecycle, one line per event (started, owns a name, a session changed).
//! - `debug`: per request or per frame. Off unless asked for.
//!
//! # Never log
//!
//! File contents, the clipboard, passwords or tokens, notification bodies, and the full command
//! lines of other people's processes. A path or an app id is fine; what is inside is not.

use alder_domain::AppId;
use core::fmt;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer, Registry};

/// The environment variable that sets the filter.
pub const FILTER_VAR: &str = "ALDER_LOG";

/// The filter when [`FILTER_VAR`] is unset or unusable.
pub const DEFAULT_FILTER: &str = "info";

/// Where log lines go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sink {
    /// The systemd journal, under the application id.
    Journal,
    /// Standard error: there was no journal socket.
    Stderr,
}

/// Why [`init`] did not install a logger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitError {
    /// A logger is already installed in this process. The first one stays.
    AlreadyInitialised,
}

impl fmt::Display for InitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a logger is already installed in this process")
    }
}

impl std::error::Error for InitError {}

impl From<tracing_subscriber::util::TryInitError> for InitError {
    fn from(_: tracing_subscriber::util::TryInitError) -> Self {
        // The only way `try_init` fails is that a global default is already set.
        Self::AlreadyInitialised
    }
}

/// A filter, and why the one asked for was not used, if it was not.
pub struct Filter {
    /// The filter to install.
    pub filter: EnvFilter,
    /// Set when `directives` did not parse: what was wrong. The default filter is in `filter`.
    pub rejected: Option<String>,
}

/// The filter for `directives` (the text of [`FILTER_VAR`], if set). Pure: it reads nothing.
/// Empty or missing text is [`DEFAULT_FILTER`]; text that does not parse is [`DEFAULT_FILTER`]
/// with the reason in [`Filter::rejected`].
pub fn filter(directives: Option<&str>) -> Filter {
    let default = || EnvFilter::new(DEFAULT_FILTER);
    match directives.map(str::trim).filter(|d| !d.is_empty()) {
        None => Filter {
            filter: default(),
            rejected: None,
        },
        Some(text) => match EnvFilter::try_new(text) {
            Ok(filter) => Filter {
                filter,
                rejected: None,
            },
            Err(e) => Filter {
                filter: default(),
                rejected: Some(format!("{FILTER_VAR}={text}: {e}")),
            },
        },
    }
}

/// Installs the process's logger: the journal under `app_id`, filtered by `ALDER_LOG`, or standard
/// error if there is no journal. Call once, first in `main`.
///
/// # Errors
/// [`InitError::AlreadyInitialised`] if a logger is already installed; it is left as it was.
pub fn init(app_id: &AppId) -> Result<Sink, InitError> {
    let requested = std::env::var(FILTER_VAR).ok();
    let Filter { filter, rejected } = filter(requested.as_deref());
    let registry = Registry::default();
    let (sink, why) = match tracing_journald::layer() {
        Ok(layer) => {
            let layer = layer.with_syslog_identifier(app_id.as_str().to_owned());
            registry
                .with(layer.with_filter(filter))
                .try_init()
                .map_err(InitError::from)?;
            (Sink::Journal, None)
        }
        Err(e) => {
            let layer = tracing_subscriber::fmt::layer().with_writer(std::io::stderr);
            registry
                .with(layer.with_filter(filter))
                .try_init()
                .map_err(InitError::from)?;
            (Sink::Stderr, Some(e.to_string()))
        }
    };
    if let Some(why) = why {
        tracing::warn!(app = app_id.as_str(), %why, "no journal socket; logging to standard error");
    }
    if let Some(bad) = rejected {
        tracing::warn!(%bad, default = DEFAULT_FILTER, "ignoring an unusable log filter");
    }
    tracing::info!(app = app_id.as_str(), sink = ?sink, "logging started");
    Ok(sink)
}

#[cfg(test)]
mod tests;
