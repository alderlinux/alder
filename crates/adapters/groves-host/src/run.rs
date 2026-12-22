//! The process: take the runtime lock, join the bus, own `dev.alderlinux.Groves` exclusively,
//! serve `dev.alderlinux.Groves1`, run the [`Host`] on the main loop and leave when it says so.
//!
//! The order is the contract. The lock comes first, so a second bus cannot make a second
//! writer. The object is exported before the name is requested, so the first call the bus
//! delivers finds it. The name is requested without queueing and without replacement, so an owner
//! is never displaced and a loser leaves at once. Podman is touched (which writes Groves' own
//! scripts) only after both are held. Nothing here initialises a toolkit or opens a display.

use crate::bridge::Served;
use crate::host::{self, Config, Event, Exit, Host, Mailbox};
use crate::iface::{self, Act, Answer};
use crate::lock::{LockError, RuntimeLock};
use gio::prelude::*;
use groves_kernel::GroveId;
use groves_service::snapshot::{self, Entry};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Which bus to join.
#[derive(Clone, Debug)]
pub enum Bus {
    /// The user's session bus, as `DBUS_SESSION_BUS_ADDRESS` names it.
    Session,
    /// A bus at this address (a private one in a test).
    Address(String),
}

/// What to run.
#[derive(Clone, Debug)]
pub struct Options {
    /// The host's setup.
    pub config: Config,
    /// The user's runtime directory, where the lock is.
    pub runtime_dir: PathBuf,
    /// The bus.
    pub bus: Bus,
    /// How often the loop asks the host for the time's verdict.
    pub tick: Duration,
}

/// How the process ended: the exit status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    /// The host ended because it was idle, or was told to by a signal.
    Done = 0,
    /// The bus or the name was lost; the work in flight ran to its end first.
    Lost = 1,
    /// Another service holds the runtime lock: one writer for each user.
    LockBusy = 73,
    /// There is no usable runtime directory, or it is not safe.
    NoRuntimeDirectory = 74,
    /// There is no bus. Nothing is written without one.
    NoBus = 75,
    /// The name is owned by another process.
    NameTaken = 76,
}

impl Code {
    /// The process's exit status.
    #[must_use]
    pub fn status(self) -> u8 {
        self as u8
    }
}

/// Posts events to the main loop from any thread. One host a process.
#[derive(Clone)]
pub struct LoopMail;

/// Where an event is handled, on the loop's thread.
type Handler = Rc<dyn Fn(Event)>;

thread_local! {
    static DISPATCH: RefCell<Option<Handler>> = const { RefCell::new(None) };
}

impl Mailbox for LoopMail {
    fn post(&self, event: Event) {
        // Never run inline, even on the loop's own thread: a handler that posts must not be
        // re-entered.
        glib::idle_add_once(move || {
            let handler = DISPATCH.with(|d| d.borrow().clone());
            if let Some(handler) = handler {
                handler(event);
            }
        });
    }
}

/// What a window attached to the host in its own process hears and does (#960).
pub struct Hooks {
    /// Something a snapshot or the rows can show changed, or work began or ended.
    pub changed: Box<dyn Fn()>,
    /// `OpenTerminal(name)` selected this grove: opening a terminal needs the window.
    pub open_terminal: Box<dyn Fn(GroveId)>,
}

struct Service {
    host: RefCell<Host<LoopMail>>,
    served: RefCell<Option<Served>>,
    published: RefCell<Vec<Entry>>,
    revision: Cell<u64>,
    working: Cell<bool>,
    /// `None` when the host is attached to a window's own loop and does not end the process.
    main: Option<glib::MainLoop>,
    hooks: Option<Hooks>,
    code: Cell<Code>,
    ending: Cell<bool>,
}

impl Service {
    /// Send the signals for what changed since the last publication.
    fn publish(&self) {
        let now = self.host.borrow().entries();
        let before = self.published.replace(now.clone());
        {
            let served = self.served.borrow();
            if let Some(served) = served.as_ref() {
                served.announce(&snapshot::announcements(&before, &now));
            }
        }
        // Whatever a snapshot shows, a job's step included, advances its revision.
        let revision = self.host.borrow_mut().snapshot(Instant::now()).revision.0;
        let advanced = self.revision.replace(revision) != revision;
        if advanced {
            let served = self.served.borrow();
            if let Some(served) = served.as_ref() {
                served.announce_revision(revision);
            }
        }
        let working = self.host.borrow().working();
        let busy_changed = self.working.replace(working) != working;
        if before != now || advanced || busy_changed {
            if let Some(hooks) = &self.hooks {
                (hooks.changed)();
            }
        }
    }

    /// Stop admitting, take the object off the bus, and leave once the work in flight is done.
    fn lose(&self, code: Code) {
        if self.ending.replace(true) {
            return;
        }
        self.code.set(code);
        {
            let mut served = self.served.borrow_mut();
            if let Some(served) = served.as_mut() {
                served.withdraw();
            }
        }
        self.host.borrow_mut().begin_drain();
    }

    fn quit(&self, code: Code) {
        self.code.set(code);
        if let Some(main) = &self.main {
            main.quit();
        }
    }
}

/// Run the service to its end.
#[must_use]
pub fn run(options: &Options) -> Code {
    let lock = match RuntimeLock::acquire(&options.runtime_dir) {
        Ok(lock) => lock,
        Err(LockError::Busy(path)) => {
            tracing::error!("another service holds {}", path.display());
            return Code::LockBusy;
        }
        Err(e) => {
            tracing::error!("{e}");
            return Code::NoRuntimeDirectory;
        }
    };
    let connection = match connect(&options.bus) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("no bus: {e}; nothing is served and nothing is written");
            return Code::NoBus;
        }
    };
    // A closed bus is the drain's trigger, not a process exit.
    connection.set_exit_on_close(false);

    let main = glib::MainLoop::new(None, false);
    let service = Rc::new(Service {
        host: RefCell::new(Host::new(
            LoopMail,
            Config {
                epoch: lock.epoch(),
                ..options.config.clone()
            },
            Instant::now(),
        )),
        served: RefCell::new(None),
        published: RefCell::new(Vec::new()),
        revision: Cell::new(0),
        working: Cell::new(false),
        main: Some(main.clone()),
        hooks: None,
        code: Cell::new(Code::Done),
        ending: Cell::new(false),
    });

    let s = Rc::clone(&service);
    DISPATCH.with(|d| {
        *d.borrow_mut() = Some(Rc::new(move |event| {
            s.host.borrow_mut().handle(event, Instant::now());
            s.publish();
            if !s.host.borrow().admitting() {
                s.lose(Code::Lost);
            }
        }));
    });

    // The object first, then the name.
    let s = Rc::clone(&service);
    let served = Served::register(&connection, iface::VERSION, move |method, params| {
        let call = iface::parse(method, params)?;
        let reply = s
            .host
            .borrow_mut()
            .call(call, Instant::now(), host::new_id)?;
        s.publish();
        Ok(reply.to_variant())
    });
    match served {
        Ok(served) => *service.served.borrow_mut() = Some(served),
        Err(e) => {
            tracing::error!("could not export {}: {e}", iface::INTERFACE);
            return Code::NoBus;
        }
    }

    // Ask for the name by hand, not through `gio::bus_own_name`: that one does not queue and
    // reports loss, but its binding panics when the connection itself closes.
    let s = Rc::clone(&service);
    let _lost = connection.subscribe_to_signal(
        Some("org.freedesktop.DBus"),
        Some("org.freedesktop.DBus"),
        Some("NameLost"),
        Some("/org/freedesktop/DBus"),
        Some(iface::NAME),
        gio::DBusSignalFlags::NONE,
        move |_| {
            tracing::error!("lost {}: no longer admitting calls", iface::NAME);
            s.lose(Code::Lost);
        },
    );
    match request_name(&connection) {
        Ok(true) => {}
        Ok(false) => {
            tracing::error!("{} is owned by another process", iface::NAME);
            return Code::NameTaken;
        }
        Err(e) => {
            tracing::error!("could not ask for {}: {e}", iface::NAME);
            return Code::NoBus;
        }
    }
    // Both the lock and the name are held: only now is Podman touched.
    service.host.borrow_mut().connect();

    // The signal comes from the bus's own thread; the loop hears of it as an event.
    connection.connect_closed(move |_, remote, error| {
        let why = error.map_or_else(String::new, |e| e.message().to_owned());
        LoopMail.post(Event::Lost(format!(
            "the bus connection closed ({}): {why}",
            if remote { "by the bus" } else { "here" }
        )));
    });

    let s = Rc::clone(&service);
    glib::timeout_add_local(options.tick, move || {
        let verdict = s.host.borrow_mut().tick(Instant::now());
        s.publish();
        match verdict {
            Some(Exit::Idle) => {
                s.quit(Code::Done);
                glib::ControlFlow::Break
            }
            Some(Exit::Drained) => {
                let code = s.code.get();
                s.quit(code);
                glib::ControlFlow::Break
            }
            None => glib::ControlFlow::Continue,
        }
    });

    for signal in [2, 15] {
        let s = Rc::clone(&service);
        glib_unix::unix_signal_add_local(signal, move || {
            s.lose(Code::Done);
            glib::ControlFlow::Break
        });
    }

    main.run();
    let code = service.code.get();
    DISPATCH.with(|d| *d.borrow_mut() = None);
    drop(lock);
    code
}

fn connect(bus: &Bus) -> Result<gio::DBusConnection, glib::Error> {
    match bus {
        Bus::Session => gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE),
        Bus::Address(address) => gio::DBusConnection::for_address_sync(
            address,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
            None,
            gio::Cancellable::NONE,
        ),
    }
}

/// `RequestName` with `DO_NOT_QUEUE` and no replacement: the answer is whether this process is
/// now the primary owner.
fn request_name(connection: &gio::DBusConnection) -> Result<bool, glib::Error> {
    /// `DBUS_NAME_FLAG_DO_NOT_QUEUE`.
    const DO_NOT_QUEUE: u32 = 4;
    /// `DBUS_REQUEST_NAME_REPLY_PRIMARY_OWNER`.
    const PRIMARY_OWNER: u32 = 1;
    let reply = connection.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "RequestName",
        Some(&(iface::NAME, DO_NOT_QUEUE).to_variant()),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        -1,
        gio::Cancellable::NONE,
    )?;
    Ok(reply
        .get::<(u32,)>()
        .is_some_and(|(code,)| code == PRIMARY_OWNER))
}

/// The host attached to a window's process (#960): the window's application already owns
/// `dev.alderlinux.Groves` and its main loop, so the host takes the lock the caller holds, serves
/// `dev.alderlinux.Groves1` (version 4) on the application's connection, and runs on that loop.
/// The window asks it for what changes a grove (start, the default) and hears of changes through
/// [`Hooks`]. It never requests the name and never ends the process.
pub struct Attached {
    service: Rc<Service>,
    _lock: RuntimeLock,
}

impl Attached {
    /// Serve the interface on `connection` and start reading Podman. `lock` is the runtime lock
    /// the caller took before it owned the name.
    ///
    /// # Errors
    ///
    /// [`Code::NoBus`] when the object cannot be exported.
    pub fn attach(
        connection: &gio::DBusConnection,
        lock: RuntimeLock,
        config: Config,
        hooks: Hooks,
    ) -> Result<Self, Code> {
        let service = Rc::new(Service {
            host: RefCell::new(Host::new(
                LoopMail,
                Config {
                    epoch: lock.epoch(),
                    ..config
                },
                Instant::now(),
            )),
            served: RefCell::new(None),
            published: RefCell::new(Vec::new()),
            revision: Cell::new(0),
            working: Cell::new(false),
            main: None,
            hooks: Some(hooks),
            code: Cell::new(Code::Done),
            ending: Cell::new(false),
        });
        let s = Rc::clone(&service);
        DISPATCH.with(|d| {
            *d.borrow_mut() = Some(Rc::new(move |event| {
                s.host.borrow_mut().handle(event, Instant::now());
                s.publish();
                if !s.host.borrow().admitting() {
                    s.lose(Code::Lost);
                }
            }));
        });
        let s = Rc::clone(&service);
        let served = Served::register(connection, iface::VERSION, move |method, params| {
            let call = iface::parse(method, params)?;
            if matches!(call, iface::Call::OpenTerminal(_)) {
                // Only a window can open a terminal: the window's own hook does it.
                let answer = iface::answer(&s.host.borrow().directory(), call, host::new_id)?;
                return match (answer, &s.hooks) {
                    (Answer::Act(Act::OpenTerminal(id)), Some(hooks)) => {
                        (hooks.open_terminal)(id);
                        Ok(None)
                    }
                    (Answer::Reply(reply), _) => Ok(reply.to_variant()),
                    _ => Err(iface::Fault::refused("no window to open a terminal")),
                };
            }
            let reply = s
                .host
                .borrow_mut()
                .call(call, Instant::now(), host::new_id)?;
            s.publish();
            Ok(reply.to_variant())
        });
        match served {
            Ok(served) => *service.served.borrow_mut() = Some(served),
            Err(e) => {
                tracing::error!("could not export {}: {e}", iface::INTERFACE);
                return Err(Code::NoBus);
            }
        }
        let s = Rc::clone(&service);
        let lost = connection.subscribe_to_signal(
            Some("org.freedesktop.DBus"),
            Some("org.freedesktop.DBus"),
            Some("NameLost"),
            Some("/org/freedesktop/DBus"),
            Some(iface::NAME),
            gio::DBusSignalFlags::NONE,
            move |_| {
                tracing::error!("lost {}: no longer admitting calls", iface::NAME);
                s.lose(Code::Lost);
            },
        );
        // Kept for the life of the process: the connection is the application's.
        std::mem::forget(lost);
        {
            let mut host = service.host.borrow_mut();
            host.window_opened();
            host.connect();
        }
        let s = Rc::clone(&service);
        glib::timeout_add_local(Duration::from_millis(250), move || {
            // The window decides when the process ends; the verdict is not acted on.
            s.host.borrow_mut().tick(Instant::now());
            s.publish();
            glib::ControlFlow::Continue
        });
        Ok(Self {
            service,
            _lock: lock,
        })
    }

    /// Use the host: start a grove, choose the default, read what it knows. Whatever changed is
    /// published to the bus and to the hooks afterwards.
    pub fn with<R>(&self, f: impl FnOnce(&mut Host<LoopMail>) -> R) -> R {
        let result = f(&mut self.service.host.borrow_mut());
        self.service.publish();
        result
    }
}
