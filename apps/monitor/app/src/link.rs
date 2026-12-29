//! The bus side of [`model::link`]: the signals in, the reads out, and identity-bound
//! grove stops (#1402). All the deciding is the model's.
use std::{
    cell::RefCell,
    collections::BTreeSet,
    rc::Rc,
    time::{Duration, Instant},
};

use alder_proc::{CgroupPath, Millis};
use groves_client::{BUS_NAME, GroveClient};
use groves_core::jobs::{self, Outcome, Seen, Tracker};
use groves_core::location::Roots;
use groves_core::port::{GroveJobs, GroveResources, Groves, PortError, Subscription};
use libadwaita::{gio, glib};

use crate::model::{
    Directory,
    apps::{StopTarget, stop_bound},
    link::{Answer, Command, Event, Link},
};

/// How long an ask waits for a Groves the bus is still starting.
const COLD: Duration = Duration::from_secs(20);
/// How long to observe an admitted stop job before giving up and reporting failure.
const STOP_WAIT: Duration = Duration::from_secs(30);

/// The session bus's Groves. Building it starts nothing.
pub fn client() -> Result<GroveClient, PortError> {
    let home = glib::home_dir();
    GroveClient::connect(Roots {
        groves: home.join("Groves"),
        home,
    })
}

/// `List`, `Resources` and (on interface v4+) `Snapshot`, off the main thread.
fn ask() -> Answer {
    let read = || -> Result<_, PortError> {
        let port = client()?.with_autostart(COLD);
        let version = port.served_version()?;
        let entries = port.list()?;
        let resources = port.resources()?;
        let snapshot = if version >= jobs::SINCE {
            Some(port.snapshot()?)
        } else {
            None
        };
        Ok((entries, resources, snapshot))
    };
    match read() {
        Ok((entries, resources, Some(snapshot))) => {
            Directory::join_with_snapshot(entries, resources, &snapshot)
                .map_or(Answer::Torn, Answer::Rows)
        }
        Ok((entries, resources, None)) => {
            Directory::join(entries, resources).map_or(Answer::Torn, Answer::Rows)
        }
        Err(error) => {
            tracing::debug!(?error, "Groves did not answer");
            Answer::Unreachable
        }
    }
}

struct Inner {
    link: RefCell<Link>,
    started: Instant,
}

impl Inner {
    fn step(self: &Rc<Self>, event: Event) {
        if self.link.borrow_mut().step(event) == Command::Ask {
            let inner = Rc::downgrade(self);
            alder_ui::tasks::spawn_local(async move {
                let answer = alder_ui::tasks::spawn_blocking(ask)
                    .await
                    .unwrap_or(Answer::Unreachable);
                if let Some(inner) = inner.upgrade() {
                    inner.step(Event::Answered(answer));
                }
            });
        }
    }
}

/// Lives as long as the window's sampling; dropping it stops the watches.
pub struct GroveLink {
    inner: Rc<Inner>,
    _watches: Vec<Subscription>,
}

impl GroveLink {
    /// Subscribe first, then ask.
    pub fn open() -> Self {
        let inner = Rc::new(Inner {
            link: RefCell::default(),
            started: Instant::now(),
        });
        let mut watches: Vec<Subscription> = Vec::new();
        let announce = |inner: &Rc<Inner>| {
            let weak = Rc::downgrade(inner);
            move || {
                if let Some(inner) = weak.upgrade() {
                    inner.step(Event::Announced);
                }
            }
        };
        match client() {
            Ok(port) => {
                let changed = announce(&inner);
                watches.push(port.watch(Box::new(move |_| changed())));
                let changed = announce(&inner);
                watches.push(port.watch_resources(Box::new(move |_| changed())));
                let changed = announce(&inner);
                watches.push(port.watch_changes(Box::new(move |_| changed())));
            }
            Err(error) => tracing::warn!(?error, "cannot watch Groves"),
        }
        match gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
            Ok(bus) => {
                let weak = Rc::downgrade(&inner);
                watches.push(Box::new(bus.subscribe_to_signal(
                    Some("org.freedesktop.DBus"),
                    Some("org.freedesktop.DBus"),
                    Some("NameOwnerChanged"),
                    Some("/org/freedesktop/DBus"),
                    Some(BUS_NAME),
                    gio::DBusSignalFlags::NONE,
                    move |signal| {
                        if let Some(inner) = weak.upgrade()
                            && let Some((_, _, new)) =
                                signal.parameters.get::<(String, String, String)>()
                            && !new.is_empty()
                        {
                            inner.step(Event::Appeared);
                        }
                    },
                )));
            }
            Err(error) => tracing::warn!(%error, "cannot watch the session bus"),
        }
        inner.step(Event::Opened);
        Self {
            inner,
            _watches: watches,
        }
    }

    /// The rows to attribute the next reading by.
    pub fn directory(&self) -> Directory {
        self.inner.link.borrow().directory().clone()
    }

    /// Request a fresh snapshot from Groves (for example after a stop job ends).
    pub fn refresh(&self) {
        self.inner.step(Event::Announced);
    }

    /// The containers the reading just taken holds.
    pub fn sampled(&self, containers: BTreeSet<CgroupPath>) {
        let now = u64::try_from(self.inner.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.inner.step(Event::Sampled {
            now: Millis::new(now),
            containers,
        });
    }

    /// Stop the exact shown grove through the versioned `StopJob` contract (#1402),
    /// off the main thread. Refuses immediately if the current directory no longer
    /// matches `target`, and never falls back to an unpinned stop by name.
    pub fn stop(self: &Rc<Self>, target: StopTarget, on_done: impl Fn(bool) + 'static) {
        let directory = self.directory();
        if directory.stop_target(&target.key).as_ref() != Some(&target) {
            on_done(false);
            return;
        }
        let weak = Rc::downgrade(self);
        alder_ui::tasks::spawn_local(async move {
            let submit = alder_ui::tasks::spawn_blocking(move || {
                let port = client()?.with_autostart(COLD);
                stop_bound(&port, &directory, &target)
            })
            .await;
            let handle = match submit {
                Ok(Ok(handle)) => handle,
                Ok(Err(error)) => {
                    tracing::warn!(?error, "could not stop grove");
                    if let Some(link) = weak.upgrade() {
                        link.refresh();
                    }
                    on_done(false);
                    return;
                }
                Err(_) => {
                    on_done(false);
                    return;
                }
            };
            let mut tracker = Tracker::new(handle);
            let started = Instant::now();
            let mut away = 0u32;
            let ok = loop {
                if weak.upgrade().is_none() {
                    return;
                }
                let snap = alder_ui::tasks::spawn_blocking(move || client()?.snapshot()).await;
                match snap {
                    Ok(Ok(snapshot)) => {
                        away = 0;
                        match tracker.observe(&snapshot) {
                            Seen::Done(Outcome::Success) => break true,
                            Seen::Done(_) | Seen::Unknown(_) => break false,
                            Seen::Active(_) | Seen::Stale => {}
                        }
                    }
                    Ok(Err(_)) | Err(_) => {
                        away = away.saturating_add(1);
                        if away >= 3 {
                            break false;
                        }
                    }
                }
                if started.elapsed() >= STOP_WAIT {
                    break false;
                }
                glib::timeout_future(Duration::from_millis(250)).await;
            };
            if let Some(link) = weak.upgrade() {
                link.refresh();
            }
            on_done(ok);
        });
    }
}
