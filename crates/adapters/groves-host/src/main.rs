//! `groves-service-host`: the toolkit-free Groves service, started by the tests of #957 on private
//! buses. Not installed; `groves` is still the live service until #960.
//!
//! ```text
//! groves-service-host [--bus-address ADDRESS] [--idle-ms N] [--retry-ms N] [--podman-socket PATH]
//! ```
//!
//! With no `--bus-address` it joins the session bus. It reads `XDG_RUNTIME_DIR` for the lock and
//! `HOME`, `XDG_DATA_HOME` and `XDG_CONFIG_HOME` for Groves' files, as `groves` does.

use groves_host::host::{Config, IDLE, RETRY};
use groves_host::run::{run, Bus, Code, Options};
use std::process::ExitCode;
use std::time::Duration;

fn main() -> ExitCode {
    // Logs go to the journal, or to standard error where there is none.
    let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.Groves"));
    let mut args = std::env::args().skip(1);
    let (mut bus, mut idle, mut retry, mut socket) = (Bus::Session, IDLE, RETRY, None);
    while let Some(flag) = args.next() {
        let value = args.next();
        match (flag.as_str(), value) {
            ("--bus-address", Some(v)) => bus = Bus::Address(v),
            ("--idle-ms", Some(v)) => idle = millis(&v).unwrap_or(idle),
            ("--retry-ms", Some(v)) => retry = millis(&v).unwrap_or(retry),
            ("--podman-socket", Some(v)) => socket = Some(v.into()),
            _ => {
                tracing::error!("usage: groves-service-host [--bus-address A] [--idle-ms N] [--retry-ms N] [--podman-socket P]");
                return ExitCode::from(2);
            }
        }
    }
    let Some(paths) = groves_engine::Paths::from_env() else {
        tracing::error!("groves-service-host: HOME is not set");
        return ExitCode::from(2);
    };
    let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR") else {
        tracing::error!(
            "groves-service-host: XDG_RUNTIME_DIR is not set; use the logged-in user's session"
        );
        return ExitCode::from(Code::NoRuntimeDirectory.status());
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
    ExitCode::from(run(&options).status())
}

fn millis(text: &str) -> Option<Duration> {
    text.parse().ok().map(Duration::from_millis)
}
