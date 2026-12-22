//! The client of `dev.alderlinux.Groves1`: the one way any other Alder
//! process learns about groves, behind the [`Groves`] port.
//!
//! By default, calls block for at most [`TIMEOUT_MS`] and never start Groves:
//! asking about groves must not open a window. When Groves is not on the bus
//! the answer is [`PortError::Unavailable`]. Signals arrive on the thread
//! default main context of the thread that called [`GroveClient::watch`].

use gio::prelude::*;
use gio::{BusType, Cancellable, DBusCallFlags, DBusConnection, DBusSignalFlags};
use glib::Variant;
use groves_core::jobs::{self, JobHandle, Pin, Revision, Selection, Snapshot};
use groves_core::location::Roots;
use groves_core::port::{
    Change, GroveInfo, GroveJobs, GroveRecords, GroveResources, GroveState, Groves, PortError,
    Resources, Row, Subscription,
};
use groves_core::record::Record;
use groves_kernel::GroveName;

/// The well-known bus name.
pub const BUS_NAME: &str = "dev.alderlinux.Groves";
/// The object path.
pub const OBJECT_PATH: &str = "/dev/alderlinux/Groves";
/// The interface.
pub const INTERFACE: &str = "dev.alderlinux.Groves1";
/// How long a call may take before it is an error, in milliseconds.
pub const TIMEOUT_MS: i32 = 5_000;

/// The method signatures this client relies on: name, input, output. A test
/// compares them with `data/dev.alderlinux.Groves1.xml`.
pub const METHODS: [(&str, &str, &str); 14] = [
    ("List", "", "a(sssib)"),
    ("Start", "s", ""),
    ("Stop", "s", ""),
    ("OpenTerminal", "s", ""),
    ("Definitions", "", "a(sss)"),
    ("LeaveOut", "", "as"),
    ("Rebuild", "sss", ""),
    ("Resources", "", "a(ssut)"),
    ("Snapshot", "", "ttssa(sssibss)a(tsssssttbb)a(tssssss)"),
    ("StartJob", "ss", "tt"),
    ("StopJob", "ss", "tt"),
    ("CreateCurated", "ss", "tt"),
    ("Cancel", "tt", ""),
    ("SetDefault", "ss", ""),
];

/// The signal signatures this client subscribes to.
pub const SIGNALS: [(&str, &str); 4] = [
    ("Changed", "t"),
    ("GroveChanged", "ssi"),
    ("GroveRemoved", "s"),
    ("ResourcesChanged", "ssut"),
];

/// The first interface version that has `Resources` and `ResourcesChanged` (#349).
pub const RESOURCES_SINCE: u32 = 3;

const NOT_FOUND: &str = "dev.alderlinux.Groves1.Error.NotFound";
const NAME_TAKEN: &str = "dev.alderlinux.Groves1.Error.NameTaken";

enum Destination {
    Service,
    Owner(String),
    Peer,
}

impl Destination {
    fn name(&self) -> Option<&str> {
        match self {
            Self::Service => Some(BUS_NAME),
            Self::Owner(owner) => Some(owner),
            Self::Peer => None,
        }
    }
}

/// A connection to the session bus and what is needed to read groves.
pub struct GroveClient {
    connection: DBusConnection,
    roots: Roots,
    timeout_ms: i32,
    destination: Destination,
    /// `Some`: the bus starts Groves when it is not running, and a call that fails only because
    /// Groves has not finished starting is tried again for this long.
    patience: Option<std::time::Duration>,
}

impl GroveClient {
    /// Connect to the session bus.
    ///
    /// # Errors
    ///
    /// [`PortError::Unavailable`] when there is no session bus.
    pub fn connect(roots: Roots) -> Result<Self, PortError> {
        let connection = gio::bus_get_sync(BusType::Session, Cancellable::NONE)
            .map_err(|e| PortError::Unavailable(e.message().to_owned()))?;
        Ok(Self::with_connection(connection, roots))
    }

    /// Use an existing connection (a private bus in a test).
    #[must_use]
    pub fn with_connection(connection: DBusConnection, roots: Roots) -> Self {
        Self {
            connection,
            roots,
            timeout_ms: TIMEOUT_MS,
            destination: Destination::Service,
            patience: None,
        }
    }

    /// Use a peer-to-peer connection straight to a service (a test with no bus daemon): calls
    /// carry no bus name.
    #[must_use]
    pub fn with_peer_connection(connection: DBusConnection, roots: Roots) -> Self {
        Self {
            destination: Destination::Peer,
            ..Self::with_connection(connection, roots)
        }
    }

    /// Address calls and subscriptions only to the current owner's unique bus name.
    /// This never starts Groves, even with [`Self::with_autostart`]. Pinning again
    /// checks the same owner, never a replacement. The lookup takes at most
    /// [`TIMEOUT_MS`], or the client's shorter timeout.
    ///
    /// This pins a connection, not a grove's identity or a lease on [`BUS_NAME`].
    /// An owner that gives up the name but stays connected can still answer.
    /// Subscribe before reading, cancel pending work and invalidate selections
    /// on observed name loss or removal, and revalidate before acting. Cancellation
    /// cannot recall a call already sent.
    ///
    /// # Errors
    ///
    /// [`PortError::Unavailable`] on a peer connection or if the owner is absent
    /// or unreachable, [`PortError::Malformed`] for an invalid owner reply, or
    /// [`PortError::Refused`] if the bus refuses the lookup.
    pub fn pinned(&self) -> Result<Self, PortError> {
        let name = self
            .destination
            .name()
            .ok_or_else(|| PortError::Unavailable("a direct peer has no bus owner".to_owned()))?;
        let reply = self
            .connection
            .call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "GetNameOwner",
                Some(&(name,).to_variant()),
                None,
                DBusCallFlags::NO_AUTO_START,
                self.timeout_ms.clamp(0, TIMEOUT_MS),
                Cancellable::NONE,
            )
            .map_err(|e| map_error(&e))?;
        let (owner,) = reply
            .get::<(String,)>()
            .filter(|(owner,)| gio::dbus_is_unique_name(owner))
            .ok_or_else(|| {
                PortError::Malformed("GetNameOwner did not return a unique name".to_owned())
            })?;
        Ok(Self {
            connection: self.connection.clone(),
            roots: self.roots.clone(),
            timeout_ms: self.timeout_ms,
            destination: Destination::Owner(owner),
            patience: None,
        })
    }

    /// The same client for a caller that needs Groves and may wait for it (Home backup): the bus
    /// starts Groves if it is not running, and a call that fails only because Groves has not yet
    /// exported its object or reached Podman is tried again for up to `patience`.
    /// Has no effect on a [pinned client](Self::pinned).
    #[must_use]
    pub fn with_autostart(mut self, patience: std::time::Duration) -> Self {
        if !matches!(self.destination, Destination::Owner(_)) {
            self.patience = Some(patience);
        }
        self
    }

    /// The same client whose calls never make the bus start Groves: for a diagnosis, which
    /// must change nothing.
    #[must_use]
    pub fn without_autostart(mut self) -> Self {
        self.patience = None;
        self
    }

    /// Whether the bus knows how to start Groves when it is not running. Starts nothing.
    ///
    /// # Errors
    ///
    /// [`PortError`] when the bus cannot be asked or answers wrongly.
    pub fn activatable(&self) -> Result<bool, PortError> {
        let reply = self
            .connection
            .call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "ListActivatableNames",
                None,
                None,
                DBusCallFlags::NO_AUTO_START,
                self.timeout_ms,
                Cancellable::NONE,
            )
            .map_err(|e| map_error(&e))?;
        reply
            .get::<(Vec<String>,)>()
            .map(|(names,)| names.iter().any(|n| n == BUS_NAME))
            .ok_or_else(|| {
                PortError::Malformed("ListActivatableNames did not return names".to_owned())
            })
    }

    /// The same client with calls that give up after `ms` milliseconds instead of
    /// [`TIMEOUT_MS`]: for a caller that must not wait, such as a launcher opening.
    #[must_use]
    pub fn with_timeout(mut self, ms: i32) -> Self {
        self.timeout_ms = ms;
        self
    }

    fn call(&self, method: &str, params: Option<&Variant>) -> Result<Variant, PortError> {
        self.call_on(INTERFACE, method, params)
    }

    fn call_on(
        &self,
        interface: &str,
        method: &str,
        params: Option<&Variant>,
    ) -> Result<Variant, PortError> {
        self.call_raw(interface, method, params)
            .map_err(|e| map_error(&e))
    }

    fn call_raw(
        &self,
        interface: &str,
        method: &str,
        params: Option<&Variant>,
    ) -> Result<Variant, glib::Error> {
        let flags = if self.patience.is_some() {
            DBusCallFlags::NONE
        } else {
            DBusCallFlags::NO_AUTO_START
        };
        let started = std::time::Instant::now();
        loop {
            let reply = self.connection.call_sync(
                self.destination.name(),
                OBJECT_PATH,
                interface,
                method,
                params,
                None,
                flags,
                self.timeout_ms,
                Cancellable::NONE,
            );
            match reply {
                Ok(v) => return Ok(v),
                Err(e) => match self.patience {
                    Some(wait) if is_starting(&e) && started.elapsed() < wait => {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                    _ => return Err(e),
                },
            }
        }
    }

    fn by_name(&self, method: &str, name: &GroveName) -> Result<(), PortError> {
        self.call(method, Some(&(name.as_str(),).to_variant()))
            .map(|_| ())
    }
}

/// An error of a call of the jobs contract. A service that does not have the method (version 3,
/// or older) and one that has not read Podman yet are both "unavailable for this contract": the
/// caller says so and does not fall back to a legacy write.
fn map_job_error(e: &glib::Error) -> PortError {
    let remote = gio::DBusError::remote_error(e);
    let mut plain = e.clone();
    gio::DBusError::strip_remote_error(&mut plain);
    match remote.as_deref() {
        Some("org.freedesktop.DBus.Error.UnknownMethod") => PortError::Unavailable(
            "this Groves does not serve interface version 4 (jobs)".to_owned(),
        ),
        Some("dev.alderlinux.Groves1.Error.NotReady") => {
            PortError::Unavailable(format!("Groves is not ready: {}", plain.message()))
        }
        _ => map_error(e),
    }
}

/// Groves owns its bus name before it exports its object and before it reaches Podman: until
/// then a call fails with one of these, and the same call a moment later works.
fn is_starting(e: &glib::Error) -> bool {
    let mut plain = e.clone();
    let remote = gio::DBusError::remote_error(e);
    gio::DBusError::strip_remote_error(&mut plain);
    match remote.as_deref() {
        Some(
            "org.freedesktop.DBus.Error.UnknownObject"
            | "org.freedesktop.DBus.Error.UnknownInterface"
            | "dev.alderlinux.Groves1.Error.NotReady",
        ) => true,
        // GDBus answers a call to an object path that has no interface yet this way; a method
        // that does not exist is "No such method", and that one is final.
        Some("org.freedesktop.DBus.Error.UnknownMethod") => {
            plain.message().starts_with("No such interface")
        }
        _ => false,
    }
}

fn map_error(e: &glib::Error) -> PortError {
    let remote = gio::DBusError::remote_error(e);
    let mut plain = e.clone();
    gio::DBusError::strip_remote_error(&mut plain);
    let words = plain.message().to_owned();
    match remote.as_deref() {
        Some(NOT_FOUND) => PortError::NotFound(words),
        Some(NAME_TAKEN) => PortError::NameTaken(words),
        Some(
            "org.freedesktop.DBus.Error.ServiceUnknown"
            | "org.freedesktop.DBus.Error.NameHasNoOwner"
            | "org.freedesktop.DBus.Error.NoReply"
            | "org.freedesktop.DBus.Error.Disconnected",
        ) => PortError::Unavailable(words),
        _ if e.matches(gio::IOErrorEnum::TimedOut) || e.matches(gio::IOErrorEnum::Closed) => {
            PortError::Unavailable(words)
        }
        _ => PortError::Refused(words),
    }
}

impl Groves for GroveClient {
    fn list(&self) -> Result<Vec<GroveInfo>, PortError> {
        let reply = self.call("List", None)?;
        let (rows,) = reply
            .get::<(Vec<(String, String, String, i32, bool)>,)>()
            .ok_or_else(|| PortError::Malformed(format!("List returned {}", reply.type_())))?;
        rows.into_iter()
            .map(|(name, image, state, updates, is_default)| {
                GroveInfo::from_row(
                    &Row {
                        name,
                        image,
                        state,
                        updates,
                        is_default,
                    },
                    &self.roots.groves,
                )
            })
            .collect()
    }

    fn start(&self, name: &GroveName) -> Result<(), PortError> {
        self.by_name("Start", name)
    }

    fn stop(&self, name: &GroveName) -> Result<(), PortError> {
        self.by_name("Stop", name)
    }

    fn open_terminal(&self, name: &GroveName) -> Result<(), PortError> {
        self.by_name("OpenTerminal", name)
    }

    fn watch(&self, on_change: Box<dyn Fn(&Change)>) -> Subscription {
        // Keep the existing sender filter even on peers: gio's signal callback
        // requires a sender name, which a direct peer need not provide.
        let sender = match &self.destination {
            Destination::Owner(owner) => owner.as_str(),
            Destination::Service | Destination::Peer => BUS_NAME,
        };
        let on_change: std::rc::Rc<dyn Fn(&Change)> = on_change.into();
        let changed = {
            let on_change = std::rc::Rc::clone(&on_change);
            self.connection.subscribe_to_signal(
                Some(sender),
                Some(INTERFACE),
                Some("GroveChanged"),
                Some(OBJECT_PATH),
                None,
                DBusSignalFlags::NONE,
                move |signal| {
                    let Some((name, state, updates)) =
                        signal.parameters.get::<(String, String, i32)>()
                    else {
                        return;
                    };
                    if let Ok(name) = GroveName::parse(&name) {
                        on_change(&Change::Changed {
                            name,
                            state: GroveState::parse(&state),
                            updates: u32::try_from(updates).ok(),
                        });
                    }
                },
            )
        };
        let removed = self.connection.subscribe_to_signal(
            Some(sender),
            Some(INTERFACE),
            Some("GroveRemoved"),
            Some(OBJECT_PATH),
            None,
            DBusSignalFlags::NONE,
            move |signal| {
                if let Some((name,)) = signal.parameters.get::<(String,)>()
                    && let Ok(name) = GroveName::parse(&name)
                {
                    on_change(&Change::Removed(name));
                }
            },
        );
        Box::new((changed, removed))
    }
}

/// The row a `ResourcesChanged` signal carries: `(name, cgroup, cpu_limit, memory_limit)`.
/// A signal that is not that, or names no grove, is not an announcement.
fn changed_row(parameters: &Variant) -> Option<Resources> {
    let (name, cgroup, cpu, memory) = parameters.get::<(String, String, u32, u64)>()?;
    Resources::from_wire(&name, &cgroup, cpu, memory).ok()
}

impl GroveClient {
    /// The interface version the running Groves serves.
    ///
    /// # Errors
    ///
    /// [`PortError`] when Groves cannot be asked or answers wrongly.
    pub fn served_version(&self) -> Result<u32, PortError> {
        let reply = self.call_on(
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&(INTERFACE, "Version").to_variant()),
        )?;
        reply
            .get::<(Variant,)>()
            .and_then(|(v,)| v.get::<u32>())
            .ok_or_else(|| PortError::Malformed(format!("Version returned {}", reply.type_())))
    }
}

impl GroveResources for GroveClient {
    fn resources(&self) -> Result<Vec<Resources>, PortError> {
        // An older Groves has no such method: it reads as "Groves cannot be reached", the state
        // a caller already draws, and not as a refusal.
        let version = self.served_version()?;
        if version < RESOURCES_SINCE {
            return Err(PortError::Unavailable(format!(
                "this Groves serves interface version {version}; Resources came in {RESOURCES_SINCE}"
            )));
        }
        let reply = self.call("Resources", None)?;
        let (rows,) = reply
            .get::<(Vec<(String, String, u32, u64)>,)>()
            .ok_or_else(|| PortError::Malformed(format!("Resources returned {}", reply.type_())))?;
        rows.into_iter()
            .map(|(name, cgroup, cpu, memory)| Resources::from_wire(&name, &cgroup, cpu, memory))
            .collect()
    }

    fn watch_resources(&self, on_change: Box<dyn Fn(&Resources)>) -> Subscription {
        Box::new(self.connection.subscribe_to_signal(
            self.destination.name(),
            Some(INTERFACE),
            Some("ResourcesChanged"),
            Some(OBJECT_PATH),
            None,
            DBusSignalFlags::NONE,
            move |signal| {
                if let Some(row) = changed_row(signal.parameters) {
                    on_change(&row);
                }
            },
        ))
    }
}

impl GroveRecords for GroveClient {
    fn definitions(&self) -> Result<Vec<Record>, PortError> {
        let reply = self.call("Definitions", None)?;
        let (rows,) = reply
            .get::<(Vec<(String, String, String)>,)>()
            .ok_or_else(|| {
                PortError::Malformed(format!("Definitions returned {}", reply.type_()))
            })?;
        rows.into_iter()
            .map(|(name, image, settings)| {
                let settings = serde_json::from_str(&settings).map_err(|e| {
                    PortError::Malformed(format!("the settings of {name} are not JSON: {e}"))
                })?;
                Ok(Record {
                    name,
                    image,
                    settings,
                })
            })
            .collect()
    }

    fn leave_out(&self) -> Result<Vec<String>, PortError> {
        let reply = self.call("LeaveOut", None)?;
        let (paths,) = reply
            .get::<(Vec<String>,)>()
            .ok_or_else(|| PortError::Malformed(format!("LeaveOut returned {}", reply.type_())))?;
        Ok(paths)
    }

    fn rebuild(&self, record: &Record) -> Result<(), PortError> {
        self.call(
            "Rebuild",
            Some(
                &(
                    record.name.as_str(),
                    record.image.as_str(),
                    record.settings.to_string().as_str(),
                )
                    .to_variant(),
            ),
        )
        .map(|_| ())
        // The service's words are not the name; the caller knows which name it asked for.
        .map_err(|e| match e {
            PortError::NameTaken(_) => PortError::NameTaken(record.name.clone()),
            other => other,
        })
    }
}

/// What Home backup asks of Groves, answered over the bus: `alder-backupd` holds one of these.
impl alder_backup::GroveSource for GroveClient {
    fn records(&self) -> Result<Vec<alder_backup::GroveRecord>, alder_backup::SourceError> {
        let failed = |e: PortError| alder_backup::SourceError::Failed(e.to_string());
        self.definitions()
            .map_err(failed)?
            .into_iter()
            .map(|r| {
                let name = alder_fileops::Name::new(&r.name)
                    .map_err(|e| alder_backup::SourceError::Failed(format!("{}: {e:?}", r.name)))?;
                Ok(alder_backup::GroveRecord {
                    name,
                    image: r.image,
                    settings: alder_backup::GroveSettings::new(r.settings),
                })
            })
            .collect()
    }

    fn leave_out(&self) -> Result<Vec<alder_fileops::Path>, alder_backup::SourceError> {
        GroveRecords::leave_out(self)
            .map_err(|e| alder_backup::SourceError::Failed(e.to_string()))?
            .into_iter()
            .map(|p| {
                alder_fileops::Path::parse(&p)
                    .map_err(|e| alder_backup::SourceError::Failed(format!("{p}: {e:?}")))
            })
            .collect()
    }

    fn rebuild(&self, record: &alder_backup::GroveRecord) -> Result<(), alder_backup::SourceError> {
        let wire = Record {
            name: record.name.as_str().to_owned(),
            image: record.image.clone(),
            settings: record.settings.json().clone(),
        };
        GroveRecords::rebuild(self, &wire).map_err(|e| match e {
            PortError::NameTaken(_) => alder_backup::SourceError::NameTaken(record.name.clone()),
            other => alder_backup::SourceError::Failed(other.to_string()),
        })?;
        // `Rebuild` returns once Groves has taken the grove on; the image is pulled afterwards.
        // Rebuilt means it came up, so wait for that (#842).
        self.until_built(record.name.as_str())
    }
}

/// How long a rebuilt grove may take to come up (an image to pull), and how long Groves may take to
/// list it at all.
const BUILD_PATIENCE: std::time::Duration = std::time::Duration::from_secs(20 * 60);
const LISTED_PATIENCE: std::time::Duration = std::time::Duration::from_secs(15);

impl GroveClient {
    /// Wait until the grove called `name` is no longer being created; a grove that ends in
    /// error is a failure, whatever `Rebuild` answered.
    fn until_built(&self, name: &str) -> Result<(), alder_backup::SourceError> {
        let failed = |words: &str| alder_backup::SourceError::Failed(words.to_owned());
        let started = std::time::Instant::now();
        loop {
            let seen = self
                .list()
                .map_err(|e| alder_backup::SourceError::Failed(e.to_string()))?
                .into_iter()
                .find(|g| g.name.as_str() == name);
            match seen.map(|g| g.state) {
                Some(GroveState::Running | GroveState::Stopped | GroveState::Updating) => {
                    return Ok(());
                }
                Some(GroveState::Error | GroveState::ImageMissing) => {
                    return Err(failed(
                        "Groves could not create it. Open Groves to see why and try again.",
                    ));
                }
                Some(GroveState::Creating | GroveState::Deleting | GroveState::Other(_)) => {
                    if started.elapsed() > BUILD_PATIENCE {
                        return Err(failed(
                            "It was still being created when Home backup stopped waiting.",
                        ));
                    }
                }
                None => {
                    if started.elapsed() > LISTED_PATIENCE {
                        return Err(failed("Groves did not list it after taking it on."));
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
}

impl GroveClient {
    fn job_call(&self, method: &str, params: Option<&Variant>) -> Result<Variant, PortError> {
        self.call_raw(INTERFACE, method, params)
            .map_err(|e| map_job_error(&e))
    }

    fn job(&self, method: &str, params: &Variant) -> Result<JobHandle, PortError> {
        let reply = self.job_call(method, Some(params))?;
        let (epoch, serial) = reply
            .get::<(u64, u64)>()
            .ok_or_else(|| PortError::Malformed(format!("{method} returned {}", reply.type_())))?;
        Ok(JobHandle { epoch, serial })
    }
}

fn selection(target: &Selection) -> Variant {
    let expect = target.expect.as_ref().map(Pin::text).unwrap_or_default();
    (target.name.as_str(), expect.as_str()).to_variant()
}

impl GroveJobs for GroveClient {
    fn snapshot(&self) -> Result<Snapshot, PortError> {
        let reply = self.job_call("Snapshot", None)?;
        let wire = reply
            .get::<jobs::wire::SnapshotWire>()
            .ok_or_else(|| PortError::Malformed(format!("Snapshot returned {}", reply.type_())))?;
        jobs::wire::decode(wire)
    }

    fn start_job(&self, target: &Selection) -> Result<JobHandle, PortError> {
        self.job("StartJob", &selection(target))
    }

    fn stop_job(&self, target: &Selection) -> Result<JobHandle, PortError> {
        self.job("StopJob", &selection(target))
    }

    fn create_curated(&self, name: &GroveName, key: &str) -> Result<JobHandle, PortError> {
        self.job("CreateCurated", &(name.as_str(), key).to_variant())
            .map_err(|e| match e {
                PortError::NameTaken(_) => PortError::NameTaken(name.as_str().to_owned()),
                other => other,
            })
    }

    fn cancel(&self, job: &JobHandle) -> Result<(), PortError> {
        self.job_call("Cancel", Some(&(job.epoch, job.serial).to_variant()))
            .map(|_| ())
    }

    fn set_default(&self, target: Option<&Selection>) -> Result<(), PortError> {
        let params = match target {
            Some(t) => selection(t),
            None => ("", "").to_variant(),
        };
        self.job_call("SetDefault", Some(&params)).map(|_| ())
    }

    fn watch_changes(&self, on_change: Box<dyn Fn(Revision)>) -> Subscription {
        Box::new(self.connection.subscribe_to_signal(
            self.destination.name(),
            Some(INTERFACE),
            Some("Changed"),
            Some(OBJECT_PATH),
            None,
            DBusSignalFlags::NONE,
            move |signal| {
                if let Some((revision,)) = signal.parameters.get::<(u64,)>() {
                    on_change(Revision(revision));
                }
            },
        ))
    }
}

/// Wait for a job on the thread's main context: this is subscribed before the first read, wakes
/// on a change or after a quarter of a second, and stops at `within`.
pub struct ContextPace {
    began: std::time::Instant,
    woken: std::rc::Rc<std::cell::Cell<bool>>,
    _subscription: Subscription,
}

impl ContextPace {
    /// Subscribe to changes of the revision, then return; read after this, never before.
    #[must_use]
    pub fn subscribe(client: &GroveClient) -> Self {
        let woken = std::rc::Rc::new(std::cell::Cell::new(false));
        let flag = std::rc::Rc::clone(&woken);
        let _subscription = client.watch_changes(Box::new(move |_| flag.set(true)));
        Self {
            began: std::time::Instant::now(),
            woken,
            _subscription,
        }
    }
}

impl jobs::Pace for ContextPace {
    fn elapsed(&mut self) -> std::time::Duration {
        self.began.elapsed()
    }

    fn pause(&mut self, step: std::time::Duration) {
        let context = glib::MainContext::ref_thread_default();
        let end = std::time::Instant::now() + step;
        while !self.woken.replace(false) && std::time::Instant::now() < end {
            if !context.iteration(false) {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gr5_a_resources_changed_signal_is_its_row() {
        let v = ("rust", "/a/libpod-x.scope", 6000u32, 8u64 << 30).to_variant();
        let row = changed_row(&v).expect("a row");
        assert_eq!(row.name.as_str(), "rust");
        assert_eq!(row.cgroup.expect("cgroup").as_str(), "/a/libpod-x.scope");
        assert_eq!(row.cpu_limit.map(|c| c.get()), Some(6000));
        assert_eq!(row.memory_limit.map(|m| m.get()), Some(8 << 30));
        // A stopped grove: no cgroup, no limit.
        let stopped = ("rust", "", 0u32, 0u64).to_variant();
        let row = changed_row(&stopped).expect("a row");
        assert!(row.cgroup.is_none() && row.cpu_limit.is_none() && row.memory_limit.is_none());
    }

    #[test]
    fn a_signal_of_the_wrong_shape_or_naming_no_grove_is_ignored() {
        assert!(changed_row(&("rust", "/a", 1u32).to_variant()).is_none());
        assert!(changed_row(&("Not A Name", "", 0u32, 0u64).to_variant()).is_none());
        assert!(changed_row(&("rust", "relative", 0u32, 0u64).to_variant()).is_none());
    }
}
