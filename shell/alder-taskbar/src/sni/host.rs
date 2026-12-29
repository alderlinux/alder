//! The host: owns the watcher when it can, follows the watcher's list, keeps an [`Item`] for each
//! entry. The bar asks it for the visible items and is told when anything changed.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use alder_shell_model::tray::{ItemKey, Tray};
use glib::variant::ToVariant;

use super::item::{Item, SubscriptionBag};
use super::watcher::{self, NAME, PATH};

const TIMEOUT_MS: i32 = 2000;

struct Inner {
    conn: gio::DBusConnection,
    tray: RefCell<Tray>,
    items: RefCell<HashMap<ItemKey, Rc<Item>>>,
    subscriptions: RefCell<SubscriptionBag<gio::SignalSubscription>>,
    changed: Box<dyn Fn()>,
}

#[derive(Clone)]
pub struct Host {
    inner: Rc<Inner>,
}

impl Host {
    /// Connect to the session bus, serve the watcher if nobody else does, and start following it.
    /// `changed` runs (on the main loop) whenever the set of items or one item's picture changes.
    pub fn start(changed: impl Fn() + 'static) -> Option<Host> {
        let conn = match gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("no session bus: {e}");
                return None;
            }
        };
        let host = Host {
            inner: Rc::new(Inner {
                conn: conn.clone(),
                tray: RefCell::new(Tray::new()),
                items: RefCell::new(HashMap::new()),
                subscriptions: RefCell::new(SubscriptionBag::default()),
                changed: Box::new(changed),
            }),
        };
        watcher::serve(&conn);
        // Whether the name is ours or kded's, the host runs once the question is settled.
        let started = Rc::new(Cell::new(false));
        let go = {
            let host = host.clone();
            move |owned: bool| {
                if !started.replace(true) {
                    tracing::info!(
                        "{} {NAME}",
                        if owned {
                            "serving"
                        } else {
                            "using another process's"
                        }
                    );
                    alder_ui::tasks::spawn_local(host.clone().run(owned));
                }
            }
        };
        let (g1, g2) = (go.clone(), go);
        gio::bus_own_name_on_connection(
            &conn,
            NAME,
            gio::BusNameOwnerFlags::DO_NOT_QUEUE,
            move |_, _| g1(true),
            move |_, _| g2(false),
        );
        // The protocol wants a host to own `org.kde.StatusNotifierHost-<pid>`.
        gio::bus_own_name_on_connection(
            &conn,
            &format!("org.kde.StatusNotifierHost-{}", std::process::id()),
            gio::BusNameOwnerFlags::NONE,
            |_, _| {},
            |_, _| {},
        );
        Some(host)
    }

    /// The items to show behind the chevron, in the order they registered.
    pub fn items(&self) -> Vec<Rc<Item>> {
        let tray = self.inner.tray.borrow();
        let items = self.inner.items.borrow();
        tray.visible()
            .into_iter()
            .filter_map(|k| items.get(k).cloned())
            .collect()
    }

    pub fn needs_attention(&self) -> bool {
        self.inner.tray.borrow().needs_attention()
    }

    async fn run(self, owned: bool) {
        let conn = self.inner.conn.clone();
        if !owned {
            // kded holds the name for its `statusnotifierwatcher` module whether or not the module
            // is loaded; the object only exists once it is.
            load_kded_module(&conn).await;
        }
        let host_name = format!("org.kde.StatusNotifierHost-{}", std::process::id());
        if let Err(e) = conn
            .call_future(
                Some(NAME),
                PATH,
                NAME,
                "RegisterStatusNotifierHost",
                Some(&(host_name,).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                TIMEOUT_MS,
            )
            .await
        {
            tracing::warn!("RegisterStatusNotifierHost: {e}");
        }
        for (signal, add) in [
            ("StatusNotifierItemRegistered", true),
            ("StatusNotifierItemUnregistered", false),
        ] {
            let host = self.clone();
            let subscription = conn.subscribe_to_signal(
                None,
                Some(NAME),
                Some(signal),
                Some(PATH),
                None,
                gio::DBusSignalFlags::NONE,
                move |signal| {
                    let entry = signal
                        .parameters
                        .child_value(0)
                        .str()
                        .unwrap_or_default()
                        .to_owned();
                    if add {
                        host.add(&entry);
                    } else {
                        host.remove(&entry);
                    }
                },
            );
            self.inner.subscriptions.borrow_mut().push(subscription);
        }
        let listed = conn
            .call_future(
                Some(NAME),
                PATH,
                "org.freedesktop.DBus.Properties",
                "Get",
                Some(&(NAME, "RegisteredStatusNotifierItems").to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                TIMEOUT_MS,
            )
            .await;
        match listed {
            Ok(r) => {
                let entries = r
                    .child_value(0)
                    .as_variant()
                    .and_then(|v| v.get::<Vec<String>>())
                    .unwrap_or_default();
                for e in entries {
                    self.add(&e);
                }
            }
            Err(e) => tracing::warn!("RegisteredStatusNotifierItems: {e}"),
        }
    }

    fn add(&self, entry: &str) {
        let key = ItemKey::parse_listed(entry);
        if !self.inner.tray.borrow_mut().register(key.clone()) {
            return;
        }
        let host = self.clone();
        alder_ui::tasks::spawn_local(async move {
            let on_change: super::item::Changed = {
                let host = host.clone();
                Rc::new(move |k, status| {
                    host.inner.tray.borrow_mut().set_status(k, status);
                    (host.inner.changed)();
                })
            };
            match Item::connect(&host.inner.conn, key.clone(), on_change).await {
                Some(item) => {
                    let status = item.data().status;
                    host.inner.items.borrow_mut().insert(key.clone(), item);
                    host.inner.tray.borrow_mut().set_status(&key, status);
                    tracing::debug!("item {}{} ({:?})", key.bus_name, key.path, status);
                    (host.inner.changed)();
                }
                None => {
                    host.inner.tray.borrow_mut().unregister(&key);
                }
            }
        });
    }

    fn remove(&self, entry: &str) {
        let key = ItemKey::parse_listed(entry);
        self.inner.tray.borrow_mut().unregister(&key);
        if self.inner.items.borrow_mut().remove(&key).is_some() {
            tracing::info!("item {}{} gone", key.bus_name, key.path);
            (self.inner.changed)();
        }
    }
}

/// Ask kded to load its watcher module (a no-op when it is loaded).
async fn load_kded_module(conn: &gio::DBusConnection) {
    let reply = conn
        .call_future(
            Some("org.kde.kded6"),
            "/kded",
            "org.kde.kded6",
            "loadModule",
            Some(&("statusnotifierwatcher",).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
        )
        .await;
    if let Err(e) = reply {
        tracing::warn!("kded loadModule(statusnotifierwatcher): {e}");
    }
}
