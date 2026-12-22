//! The bus side of [`model::link`]: the signals in, the two reads out. All the
//! deciding is the model's.
use std::{
    cell::RefCell,
    collections::BTreeSet,
    rc::Rc,
    time::{Duration, Instant},
};

use alder_proc::{CgroupPath, Millis};
use groves_client::{BUS_NAME, GroveClient};
use groves_core::location::Roots;
use groves_core::port::{GroveResources, Groves, PortError, Subscription};
use libadwaita::{gio, glib};

use crate::model::{
    Directory,
    link::{Answer, Command, Event, Link},
};

/// How long an ask waits for a Groves the bus is still starting.
const COLD: Duration = Duration::from_secs(20);

/// The session bus's Groves. Building it starts nothing.
pub fn client() -> Result<GroveClient, PortError> {
    let home = glib::home_dir();
    GroveClient::connect(Roots {
        groves: home.join("Groves"),
        home,
    })
}

/// `List` and `Resources`, off the main thread.
fn ask() -> Answer {
    let read = || -> Result<_, PortError> {
        let port = client()?.with_autostart(COLD);
        Ok((port.list()?, port.resources()?))
    };
    match read() {
        Ok((entries, resources)) => {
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
            glib::spawn_future_local(async move {
                let answer = gio::spawn_blocking(ask)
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

    /// The containers the reading just taken holds.
    pub fn sampled(&self, containers: BTreeSet<CgroupPath>) {
        let now = u64::try_from(self.inner.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.inner.step(Event::Sampled {
            now: Millis::new(now),
            containers,
        });
    }
}
