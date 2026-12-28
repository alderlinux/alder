//! The service host as a command: its arguments, its environment and its exit status. The
//! `groves-service-host` binary is this, and `groves --gapplication-service` is this when the
//! session has no display (an SSH login): the bus can start Groves where no window could open.
//!
//! ```text
//! groves-service-host [--bus-address ADDRESS] [--idle-ms N] [--retry-ms N] [--podman-socket PATH]
//! ```
//!
//! With no `--bus-address` it joins the session bus. It reads `XDG_RUNTIME_DIR` for the lock and
//! `HOME`, `XDG_DATA_HOME` and `XDG_CONFIG_HOME` for Groves' files, as `groves` does.

use crate::host::run::{Bus, Code, Options, run};
use crate::host::server::{Config, IDLE, RETRY};
use std::time::Duration;

/// Run the service with these arguments (without the program name) and say how it ended.
#[must_use]
pub fn serve(args: impl IntoIterator<Item = String>) -> u8 {
    let mut args = args.into_iter();

    let (mut bus, mut idle, mut retry, mut socket) = (Bus::Session, IDLE, RETRY, None);
    while let Some(flag) = args.next() {
        let value = args.next();
        match (flag.as_str(), value) {
            ("--bus-address", Some(v)) => bus = Bus::Address(v),
            ("--idle-ms", Some(v)) => idle = millis(&v).unwrap_or(idle),
            ("--retry-ms", Some(v)) => retry = millis(&v).unwrap_or(retry),
            ("--podman-socket", Some(v)) => socket = Some(v.into()),
            _ => {
                tracing::error!(
                    "usage: groves-service-host [--bus-address A] [--idle-ms N] [--retry-ms N] [--podman-socket P]"
                );
                return 2;
            }
        }
    }
    let Some(paths) = crate::engine::Paths::from_env() else {
        tracing::error!("groves-service-host: HOME is not set");
        return 2;
    };
    let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR") else {
        tracing::error!(
            "groves-service-host: XDG_RUNTIME_DIR is not set; use the logged-in user's session"
        );
        return Code::NoRuntimeDirectory.status();
    };
    let options = Options {
        config: Config {
            paths,
            epoch: 0,
            socket,
            idle,
            retry,
        },
        runtime_dir: runtime_dir.into(),
        bus,
        tick: (idle / 4).clamp(Duration::from_millis(20), Duration::from_millis(500)),
    };
    run(&options).status()
}

fn millis(text: &str) -> Option<Duration> {
    text.parse().ok().map(Duration::from_millis)
}
