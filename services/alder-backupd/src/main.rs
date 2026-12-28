//! `alder-backupd`: owns `dev.alderlinux.Backup1` (started by the bus on first use, and with the
//! session while "back up when this drive is connected" is on), follows the chosen drive and says
//! when a run it started has ended.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use alder_backup::{Backup, Failure, Status};
use alder_backup_client::{BUS_NAME, serve};
use alder_backupd::engine::{Config, Engine};
use alder_backupd::groves::SessionGroves;
use alder_fileops::Name;
use alder_fileops_gio::GioFs;
use gio::prelude::*;

/// Without a call, a job or the switch on, the service has no reason to stay.
const IDLE_EXIT: Duration = Duration::from_secs(60);

fn notify(app: &gio::Application, status: &Status) {
    let (title, body) = match status {
        Status::Done { outcome, .. } if outcome.unreadable.is_empty() => {
            ("Backup finished", "You can remove the drive.".to_owned())
        }
        Status::Done { outcome, .. } => (
            "Backup finished",
            format!(
                "{} files could not be read. You can remove the drive.",
                outcome.unreadable.len()
            ),
        ),
        Status::Failed { reason, .. } => (
            "Backup did not finish",
            match reason {
                Failure::LocationRemoved => {
                    "The drive was removed. The earlier backup is as it was."
                }
                Failure::LocationFull => "The drive is full. The earlier backup is as it was.",
                Failure::Cancelled => "It was cancelled. The earlier backup is as it was.",
                Failure::NotReadable => "The backup holds files this account cannot read.",
                Failure::HomeFull | Failure::Io => {
                    "Something went wrong. The earlier backup is as it was."
                }
            }
            .to_owned(),
        ),
        Status::NeverBackedUp
        | Status::LocationNotConnected
        | Status::Running(..)
        | Status::Restored(_) => {
            return;
        }
    };
    let n = gio::Notification::new(title);
    n.set_body(Some(&body));
    app.send_notification(Some("backup"), &n);
}

fn setup(app: &gio::Application, hold: gio::ApplicationHoldGuard) {
    let computer = Name::new(glib::host_name().as_str())
        .or_else(|_| Name::new("computer"))
        .ok();
    let Some(computer) = computer else { return };
    let config = Config {
        home: glib::home_dir(),
        trash: glib::user_data_dir().join("Trash"),
        computer,
    };
    let engine = Rc::new(Engine::new(
        config,
        Box::new(GioFs::new()),
        Box::new(alder_backupd::settings::system_identify),
        Box::new(alder_config_gio::Store::open()),
        Arc::new(SessionGroves::new(glib::home_dir())),
    ));
    let exported = Rc::clone(&engine);
    let held = RefCell::new(None);
    gio::bus_own_name(
        gio::BusType::Session,
        BUS_NAME,
        gio::BusNameOwnerFlags::NONE,
        move |conn, _| match serve(&conn, Rc::clone(&exported) as Rc<dyn Backup>) {
            Ok(served) => *held.borrow_mut() = Some(served),
            Err(e) => tracing::error!("cannot export the object: {e}"),
        },
        |_, name| tracing::info!("owns {name}"),
        |_, name| {
            tracing::error!("lost {name}; exiting");
            std::process::exit(1);
        },
    );

    // "Back up when this drive is connected": at most once per connection.
    let handled = Rc::new(Cell::new(false));
    let started_by_drive = Rc::new(Cell::new(false));
    let try_run = {
        let (engine, handled, by_drive) = (
            Rc::clone(&engine),
            Rc::clone(&handled),
            Rc::clone(&started_by_drive),
        );
        move || {
            let Ok(settings) = engine.settings() else {
                return;
            };
            let connected = settings
                .location
                .as_ref()
                .is_some_and(|l| engine.folder_of(l).is_some());
            if !connected {
                handled.set(false);
            } else if settings.when_connected && !handled.get() {
                handled.set(true);
                if engine.back_up_now().is_ok() {
                    by_drive.set(true);
                }
            }
        }
    };
    let monitor = gio::VolumeMonitor::get();
    let again = try_run.clone();
    monitor.connect_mount_added(move |_, _| again());
    let again = try_run.clone();
    monitor.connect_mount_removed(move |_, _| again());
    try_run();
    std::mem::forget(monitor);

    let hold = RefCell::new(Some(hold));
    let app = app.clone();
    let was_running = Cell::new(false);
    glib::timeout_add_local(Duration::from_millis(250), move || {
        engine.pump();
        let running = engine.is_running();
        if was_running.get()
            && !running
            && started_by_drive.replace(false)
            && let Ok(status) = engine.status()
        {
            notify(&app, &status);
        }
        was_running.set(running);
        let keep = engine.settings().is_ok_and(|s| s.when_connected);
        if !running && !keep && engine.idle_for() > IDLE_EXIT {
            hold.take();
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}

/// `alder-backupd volumes`: the volume ids a `Location` is made of, for a developer with a drive.
fn print_volumes() -> glib::ExitCode {
    use alder_fileops::Volumes;
    match GioFs::new().volumes() {
        Ok(vs) => {
            for v in vs {
                println!("{}\t{}\t{}", v.id.get(), v.mount, v.label);
            }
            glib::ExitCode::SUCCESS
        }
        Err(e) => {
            tracing::error!("cannot list volumes: {e}");
            glib::ExitCode::FAILURE
        }
    }
}

fn main() -> glib::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("volumes") {
        return print_volumes();
    }
    let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.Backupd"));
    let app = gio::Application::new(
        Some("dev.alderlinux.Backupd"),
        gio::ApplicationFlags::empty(),
    );
    app.connect_activate(|app| {
        let hold = app.hold();
        setup(app.upcast_ref(), hold);
    });
    app.run()
}
