//! `alder-updated` binary entry point:
//! - `alder-updated` — system D-Bus daemon owning `dev.alderlinux.Update1`.
//! - `alder-updated --tick` — triggers one background update check via `dev.alderlinux.Update1`.
//! - `alder-updated --notify` — user session notifier listening for `Changed` signals.
#![forbid(unsafe_code)]

use std::path::Path;

use alder_domain::AppId;
use alder_updated::DEFAULT_RECORD_PATH;
use alder_updated::dbus::{DEFAULT_IDLE_EXIT, call_check_now, run_daemon};
use alder_updated::notify::run_notifier;

fn run_tick() -> glib::ExitCode {
    let system = match gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!(error = %e, "no system bus");
            return glib::ExitCode::FAILURE;
        }
    };
    match call_check_now(&system) {
        Ok(summary) => {
            if let Some(detail) = summary.detail.as_deref() {
                tracing::info!(
                    state = %summary.state,
                    ready_for_reboot = summary.ready_for_reboot,
                    rollback_queued = summary.rollback_queued,
                    detail = %detail,
                    "system update check finished state={}: {detail}",
                    summary.state,
                );
            } else {
                tracing::info!(
                    state = %summary.state,
                    ready_for_reboot = summary.ready_for_reboot,
                    rollback_queued = summary.rollback_queued,
                    "system update check finished state={}",
                    summary.state,
                );
            }
            glib::ExitCode::SUCCESS
        }
        Err(e) => {
            tracing::error!(error = %e, "system update check failed: {e}");
            glib::ExitCode::FAILURE
        }
    }
}

#[tauten::startup]
fn main() -> glib::ExitCode {
    let clock = tauten::cap::MonotonicClock::system();
    let arg = std::env::args().nth(1);
    match arg.as_deref() {
        None => {
            let _sink = alder_log::init(&AppId::new("dev.alderlinux.Updated"));
            run_daemon(
                Path::new(DEFAULT_RECORD_PATH),
                Some(DEFAULT_IDLE_EXIT),
                clock,
            )
        }
        Some("--no-idle-exit") => {
            let _sink = alder_log::init(&AppId::new("dev.alderlinux.Updated"));
            run_daemon(Path::new(DEFAULT_RECORD_PATH), None, clock)
        }
        Some("--tick") => {
            let _sink = alder_log::init(&AppId::new("dev.alderlinux.UpdateTick"));
            run_tick()
        }
        Some("--notify") => {
            let _sink = alder_log::init(&AppId::new("dev.alderlinux.UpdateNotify"));
            run_notifier()
        }
        Some(other) => {
            let _sink = alder_log::init(&AppId::new("dev.alderlinux.Updated"));
            tracing::error!(
                flag = other,
                "unknown option; expected none, --tick, or --notify"
            );
            glib::ExitCode::FAILURE
        }
    }
}
