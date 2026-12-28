//! Groves service host: the process that owns `dev.alderlinux.Groves` with no toolkit (#957).
//!
//! Where the window used to be the service, the service is now this: no GTK, no display, no
//! window. It answers `dev.alderlinux.Groves1` from `groves-service`'s coordinator, and a
//! window, when there is one, is a guest that presents it.
//!
//! * [`lock`]: the runtime lock, so a second bus cannot make a second writer.
//! * [`iface`]: the interface's calls and answers, read once for every bridge.
//! * [`bridge`]: serving them on a connection, on `gio` and nothing above it.
//! * [`lifecycle`]: the edge of the Start and entry reducer of `groves-core` (#1031).
//! * [`host`]: the state and the rules: admission, idle expiry, reconnection, the drain.
//! * [`run`]: the process around it.
//!
//! Live since #960: the window's process serves the interface through [`run::Attached`] and
//! `groves --gapplication-service` runs [`cli::serve`] when there is no display, so one process
//! per user is the writer and the command line, the cards and the exports are its clients.

pub mod bridge;
pub mod cli;
pub mod iface;
pub mod lifecycle;
pub mod lock;
pub mod run;
pub mod server;
