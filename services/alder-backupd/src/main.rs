//! `alder-backupd`: owns `dev.alderlinux.Backup1` (started by the bus on first use, and with the
//! session while "back up when this drive is connected" is on), follows the chosen drive and says
//! when a run it started has ended.

mod pump;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use alder_backup::port::{Backup, Change, Subscription};
use alder_backup::restore::{Choice, RestorePreview};
use alder_backup::{
    BackupError, BackupId, Failure, Found, Location, Settings, Status, Suitability,
};
use alder_backup_client::{BUS_NAME, serve};
use alder_backupd::engine::{Config, Engine};
use alder_backupd::groves::SessionGroves;
use alder_fileops::Name;
use alder_fileops_gio::GioFs;
use gio::prelude::*;
use pump::{PumpAction, PumpState, remaining_idle_delay};

/// Without a call, a job or the switch on, the service has no reason to stay.
const IDLE_EXIT: Duration = Duration::from_secs(60);
/// Progress pump interval while a backup or restore job is actively running.
const PUMP_INTERVAL: Duration = Duration::from_millis(250);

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

/// Owns the daemon's timers so the 250 ms pump runs ONLY while a job is active and zero periodic
/// wake-ups happen while idle with `when_connected` on (#1474).
struct Controller {
    engine: Rc<Engine>,
    app: gio::Application,
    hold: RefCell<Option<gio::ApplicationHoldGuard>>,
    state: RefCell<PumpState>,
    idle_source: RefCell<Option<glib::SourceId>>,
}

impl Controller {
    fn new(engine: Rc<Engine>, app: gio::Application, hold: gio::ApplicationHoldGuard) -> Rc<Self> {
        Rc::new(Self {
            engine,
            app,
            hold: RefCell::new(Some(hold)),
            state: RefCell::new(PumpState::default()),
            idle_source: RefCell::new(None),
        })
    }

    fn keep_alive(&self) -> bool {
        self.engine.settings().is_ok_and(|s| s.when_connected)
    }

    fn cancel_idle_timer(&self) {
        let source = self.idle_source.borrow_mut().take();
        if let Some(source) = source {
            source.remove();
        }
    }

    fn arm_idle_timer(self: &Rc<Self>) {
        self.cancel_idle_timer();
        let delay = remaining_idle_delay(IDLE_EXIT, self.engine.idle_for());
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(delay, move || {
            let Some(this) = weak.upgrade() else { return };
            // GLib already removed this one-shot source upon firing.
            this.idle_source.borrow_mut().take();
            let action = this.state.borrow_mut().on_idle_timer_fired(
                this.engine.is_running(),
                this.keep_alive(),
                this.engine.idle_for() >= IDLE_EXIT,
            );
            this.apply(action);
        });
        *self.idle_source.borrow_mut() = Some(source);
    }

    fn start_pump(self: &Rc<Self>) {
        self.cancel_idle_timer();
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(PUMP_INTERVAL, move || {
            let Some(this) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            this.engine.pump();
            let action = this
                .state
                .borrow_mut()
                .on_pump_tick(this.engine.is_running(), this.keep_alive());
            match action {
                PumpAction::ContinuePump => glib::ControlFlow::Continue,
                PumpAction::StopPump {
                    notify: should_notify,
                    arm_idle_exit,
                } => {
                    if should_notify && let Ok(status) = this.engine.status() {
                        notify(&this.app, &status);
                    }
                    if arm_idle_exit {
                        this.arm_idle_timer();
                    }
                    glib::ControlFlow::Break
                }
                other => {
                    this.apply(other);
                    glib::ControlFlow::Break
                }
            }
        });
    }

    fn apply(self: &Rc<Self>, action: PumpAction) {
        match action {
            PumpAction::StartPump => self.start_pump(),
            PumpAction::CancelIdleExit => self.cancel_idle_timer(),
            PumpAction::ResetIdleExit => self.arm_idle_timer(),
            PumpAction::ExitNow => {
                self.cancel_idle_timer();
                self.hold.take();
            }
            PumpAction::ContinuePump | PumpAction::StopPump { .. } | PumpAction::Noop => {}
        }
    }

    fn job_started(self: &Rc<Self>, by_drive: bool) {
        let action = self.state.borrow_mut().on_job_started(by_drive);
        self.apply(action);
    }

    fn activity(self: &Rc<Self>) {
        let action = self
            .state
            .borrow_mut()
            .on_activity(self.engine.is_running(), self.keep_alive());
        self.apply(action);
    }
}

/// Thin `Backup` wrapper exported over D-Bus so job starts and settings updates wake or relax the
/// pump controller without modifying `Engine`.
struct Exported {
    controller: Rc<Controller>,
}

impl Backup for Exported {
    fn settings(&self) -> Result<Settings, BackupError> {
        let result = self.controller.engine.settings();
        self.controller.activity();
        result
    }

    fn set_settings(&self, settings: Settings) -> Result<(), BackupError> {
        let result = self.controller.engine.set_settings(settings);
        self.controller.activity();
        result
    }

    fn check(&self, location: &Location) -> Result<Suitability, BackupError> {
        let result = self.controller.engine.check(location);
        self.controller.activity();
        result
    }

    fn status(&self) -> Result<Status, BackupError> {
        let result = self.controller.engine.status();
        self.controller.activity();
        result
    }

    fn back_up_now(&self) -> Result<(), BackupError> {
        let result = self.controller.engine.back_up_now();
        if result.is_ok() {
            self.controller.job_started(false);
        } else {
            self.controller.activity();
        }
        result
    }

    fn cancel(&self) -> Result<(), BackupError> {
        let result = self.controller.engine.cancel();
        self.controller.activity();
        result
    }

    fn find(&self, location: &Location) -> Result<Vec<Found>, BackupError> {
        let result = self.controller.engine.find(location);
        self.controller.activity();
        result
    }

    fn preview_restore(&self, id: BackupId) -> Result<RestorePreview, BackupError> {
        let result = self.controller.engine.preview_restore(id);
        self.controller.activity();
        result
    }

    fn restore(&self, id: BackupId, choice: Option<Choice>) -> Result<(), BackupError> {
        let result = self.controller.engine.restore(id, choice);
        if result.is_ok() {
            self.controller.job_started(false);
        } else {
            self.controller.activity();
        }
        result
    }

    fn watch(&self, on_change: Box<dyn Fn(&Change)>) -> Subscription {
        self.controller.engine.watch(on_change)
    }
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
    let controller = Controller::new(Rc::clone(&engine), app.clone(), hold);
    let exported = Rc::new(Exported {
        controller: Rc::clone(&controller),
    });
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
    let try_run = {
        let (engine, handled, controller) = (
            Rc::clone(&engine),
            Rc::clone(&handled),
            Rc::clone(&controller),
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
                    controller.job_started(true);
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

    // Event-driven watch on `backup.toml` so external edits announce settings changes and update
    // idle-exit policy without any periodic polling.
    let config_file = glib::user_config_dir().join("alder").join("backup.toml");
    if let Ok(file_monitor) = gio::File::for_path(&config_file)
        .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
    {
        let c = Rc::clone(&controller);
        file_monitor.connect_changed(move |_, _, _, _| {
            c.engine.pump();
            c.activity();
        });
        std::mem::forget(file_monitor);
    }

    // Arm the one-shot idle-exit timer only if `when_connected` is off and no job is running.
    controller.activity();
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

#[tauten::startup]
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
