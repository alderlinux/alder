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
//! Staged: the `groves-service-host` binary is in no image and in no D-Bus service file. The
//! cutover that makes it the one writer, with the cards and the command line attached to it, is
//! #960.

pub mod bridge;
pub mod host;
pub mod iface;
pub mod lifecycle;
pub mod lock;
pub mod run;
