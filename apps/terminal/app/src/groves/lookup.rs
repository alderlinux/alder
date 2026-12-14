//! One private main context per outstanding lookup. It owns the watches before
//! servicing any calls and stays with the selection until delivery or closure.
use groves_client::{BUS_NAME, GroveClient};
use groves_core::{
    kernel::GroveName,
    location::Roots,
    port::{Change, GroveInfo, Groves, Subscription},
};
use libadwaita::{gio, glib};
use std::{
    rc::Rc,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

const CALL_MS: i32 = 1_000;
const COLD: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_millis(200);
pub const WAIT: Duration = Duration::from_secs(30);
pub const INITIAL: Duration = Duration::from_secs(4);
pub(super) const FINAL_CHECK: Duration = Duration::from_millis(1200);
const MAX_CHANGES: usize = 64;

pub(super) fn client(bus: gio::DBusConnection) -> GroveClient {
    let home = glib::home_dir();
    GroveClient::with_connection(
        bus,
        Roots {
            groves: home.join("Groves"),
            home,
        },
    )
    .with_timeout(CALL_MS)
}

/// One cancellation flag, a write-once name and a single service connection.
/// The worker never reads GTK state. Only the first List may activate Groves.
#[derive(Default)]
struct Guard {
    cancelled: AtomicBool,
    target: OnceLock<GroveName>,
    pinned: OnceLock<GroveClient>,
}

impl Guard {
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    fn valid(&self) -> bool {
        !self.cancelled.load(Ordering::Acquire)
    }

    fn watch(self: &Arc<Self>, port: &dyn Groves, send: mpsc::SyncSender<Change>) -> Subscription {
        let guard = self.clone();
        port.watch(Box::new(move |change| {
            // Losing a removal could let a replacement inherit the request.
            if matches!(change, Change::Removed(name) if guard.target.get() == Some(name))
                || send.try_send(change.clone()).is_err()
            {
                guard.cancel();
            }
        }))
    }

    fn owner(self: &Arc<Self>, bus: &gio::DBusConnection) -> gio::SignalSubscription {
        // Groves1 has no instance id. Never carry a name across a loss of
        // its owner, including a direct replacement on the bus.
        let guard = self.clone();
        bus.subscribe_to_signal(
            Some("org.freedesktop.DBus"),
            Some("org.freedesktop.DBus"),
            Some("NameOwnerChanged"),
            Some("/org/freedesktop/DBus"),
            Some(BUS_NAME),
            gio::DBusSignalFlags::NONE,
            move |signal| {
                if let Some((_, old, _)) = signal.parameters.get::<(String, String, String)>()
                    && !old.is_empty()
                {
                    guard.cancel();
                }
            },
        )
    }
}

/// Includes cancelled calls until their worker actually exits.
#[derive(Default)]
pub struct Lookups(Arc<()>);

impl Lookups {
    pub fn full(&self) -> bool {
        const LIMIT: usize = 8;
        Arc::strong_count(&self.0) > LIMIT
    }

    pub fn begin(&self, bus: gio::DBusConnection) -> Option<Rc<Lookup>> {
        if self.full() {
            return None;
        }
        let permit = self.0.clone();
        let context = glib::MainContext::new();
        let run = glib::MainLoop::new(Some(&context), false);
        let (send, changes) = mpsc::sync_channel(MAX_CHANGES);
        let lookup = Rc::new(Lookup {
            bus: bus.clone(),
            run: run.clone(),
            changes,
            guard: Arc::default(),
        });
        let guard = lookup.guard.clone();
        std::thread::Builder::new()
            .name("terminal-groves".into())
            .spawn(move || {
                let _permit = permit;
                if context
                    .with_thread_default(|| {
                        let _owner = guard.owner(&bus);
                        let _watch = guard.watch(&client(bus), send);
                        run.run();
                    })
                    .is_err()
                {
                    tracing::warn!("could not watch Groves");
                }
            })
            .ok()?;
        Some(lookup)
    }
}

pub struct Lookup {
    bus: gio::DBusConnection,
    run: glib::MainLoop,
    changes: mpsc::Receiver<Change>,
    guard: Arc<Guard>,
}

impl Drop for Lookup {
    fn drop(&mut self) {
        self.guard.cancel();
        // Queue even if the thread hasn't reached run() yet. Never join on GTK.
        let run = self.run.clone();
        self.run.context().spawn(async move { run.quit() });
    }
}

impl Lookup {
    fn changed(&self, target: Option<&GroveName>) -> Option<bool> {
        let mut dirty = false;
        for change in self.changes.try_iter().take(MAX_CHANGES) {
            match change {
                Change::Removed(name) if target == Some(&name) => self.guard.cancel(),
                Change::Removed(_) => dirty = true,
                Change::Changed { name, .. } => dirty |= target.is_none_or(|n| n == &name),
            }
        }
        (self.guard.valid() && !self.bus.is_closed()).then_some(dirty)
    }

    async fn call<T: Send + 'static>(
        &self,
        deadline: Instant,
        f: impl FnOnce(&Guard, gio::DBusConnection) -> Option<T> + Send + 'static,
    ) -> Option<T> {
        if Instant::now() >= deadline {
            return None;
        }
        let bus = self.bus.clone();
        let guard = self.guard.clone();
        let ctx = self.run.context();
        let job = ctx.spawn_with_priority(glib::Priority::DEFAULT_IDLE, async move {
            if !guard.valid() || Instant::now() >= deadline {
                return None;
            }
            f(&guard, bus)
        });
        let reply =
            glib::future_with_timeout(deadline.saturating_duration_since(Instant::now()), async {
                let answer = job.await.ok()??;
                // Dispatch signals queued during call_sync before accepting its reply.
                ctx.spawn_with_priority(glib::Priority::DEFAULT_IDLE, async {})
                    .await
                    .ok()?;
                Some(answer)
            })
            .await
            .ok()??;
        (Instant::now() < deadline).then_some(reply)
    }

    /// Only a fresh lookup may activate the service. An empty List can mean
    /// initial reconciliation, not necessarily an account with no groves.
    pub async fn rows(&self, name: Option<&GroveName>, end: Instant) -> Option<Vec<GroveInfo>> {
        if let Some(name) = name
            && self.guard.target.get_or_init(|| name.clone()) != name
        {
            return None;
        }
        // A split or shortcut can be a cold request too. A choice handed
        // over by the menu already has an owner and must not reactivate it.
        let fresh = self.guard.pinned.get().is_none();
        let cold = Instant::now().checked_add(COLD)?.min(end);
        self.changed(name)?;
        loop {
            let rows = self
                .call(end, move |guard, bus| {
                    if let Some(port) = guard.pinned.get() {
                        return port.list().ok();
                    }
                    let port =
                        client(bus).with_autostart(cold.saturating_duration_since(Instant::now()));
                    let rows = port.list().ok()?;
                    // Owner loss between List and GetNameOwner invalidates the
                    // lookup via the preinstalled watch before delivery.
                    guard.pinned.set(port.pinned().ok()?).ok()?;
                    Some(rows)
                })
                .await?;
            let dirty = self.changed(name)?;
            if !dirty && (!fresh || !rows.is_empty() || Instant::now() >= cold) {
                return Some(rows);
            }
            glib::timeout_future(RETRY.min(end.saturating_duration_since(Instant::now()))).await;
            self.changed(name)?;
        }
    }

    pub async fn start(&self, name: GroveName, end: Instant) -> Option<()> {
        if self.guard.target.get() != Some(&name) {
            return None;
        }
        self.changed(Some(&name))?;
        self.call(end, move |guard, _| guard.pinned.get()?.start(&name).ok())
            .await
    }

    /// Signals are hints only. A quiet service gets a final check before timeout.
    pub async fn wait(&self, name: &GroveName, end: Instant) -> Option<()> {
        while end.saturating_duration_since(Instant::now()) > FINAL_CHECK {
            glib::timeout_future(RETRY).await;
            if self.changed(Some(name))? {
                return Some(());
            }
        }
        Some(())
    }
}

#[cfg(test)]
impl Lookups {
    pub(super) fn idle(&self) -> bool {
        Arc::strong_count(&self.0) == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use groves_core::{
        fake::{FakeGroves, Request},
        port::{GroveState, PortError, Row},
    };

    fn stopped() -> (FakeGroves, GroveName) {
        let row = Row {
            name: "work".into(),
            image: "ubuntu:latest".into(),
            state: "stopped".into(),
            updates: -1,
            is_default: true,
        };
        (
            FakeGroves::new("/Groves", &[row]),
            GroveName::parse("work").unwrap(),
        )
    }

    #[test]
    fn subscribes_before_start_and_stops_watching_on_drop() {
        let (port, name) = stopped();
        let guard = Arc::new(Guard::default());
        let (send, changes) = mpsc::sync_channel(MAX_CHANGES);
        let watch = guard.watch(&port, send);
        assert!(port.requests().is_empty());
        assert_eq!(
            port.default_grove().unwrap().unwrap().state,
            GroveState::Stopped
        );
        port.start(&name).unwrap();
        assert_eq!(port.requests(), [Request::Start(name.clone())]);
        assert!(matches!(
            changes.try_recv(),
            Ok(Change::Changed {
                state: GroveState::Running,
                ..
            })
        ));
        assert_eq!(
            port.default_grove().unwrap().unwrap().state,
            GroveState::Running
        );
        drop(watch);
        port.set_state(&name, GroveState::Stopped, None);
        assert_eq!(changes.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }

    #[test]
    fn removal_and_signal_overflow_cancel_entry() {
        let (port, name) = stopped();
        let guard = Arc::new(Guard::default());
        let (send, _changes) = mpsc::sync_channel(MAX_CHANGES);
        let _watch = guard.watch(&port, send);
        guard.target.set(name.clone()).unwrap();
        port.remove(&name);
        assert!(!guard.valid());
        assert!(port.requests().is_empty());
        let (port, name) = stopped();
        let guard = Arc::new(Guard::default());
        let (send, _changes) = mpsc::sync_channel(1);
        let _watch = guard.watch(&port, send);
        port.fail_next(PortError::Refused("could not start".into()));
        assert!(port.start(&name).is_err());
        port.set_state(&name, GroveState::Running, None);
        assert!(guard.valid());
        port.set_state(&name, GroveState::Stopped, None);
        assert!(!guard.valid());
    }
}
