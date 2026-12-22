//! GTestDBus changes the environment, so this is the only test in its process.
//! No activatable services; every connection uses the disposable bus's address.

use gio::{Cancellable, DBusConnection, DBusConnectionFlags, DBusMessageFlags, TestDBus};
use glib::prelude::ToVariant;
use groves_client::{BUS_NAME, GroveClient, INTERFACE, OBJECT_PATH};
use groves_core::location::Roots;
use groves_core::port::{Change, GroveResources, Groves, PortError};
use groves_kernel::GroveName;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn connect(bus: &TestDBus) -> DBusConnection {
    DBusConnection::for_address_sync(
        &bus.bus_address().unwrap(),
        DBusConnectionFlags::AUTHENTICATION_CLIENT | DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
        Cancellable::NONE,
    )
    .unwrap()
}

fn own(service: &DBusConnection, request: bool) {
    let (method, args) = if request {
        ("RequestName", (BUS_NAME, 0u32).to_variant())
    } else {
        ("ReleaseName", (BUS_NAME,).to_variant())
    };
    let reply = service
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            method,
            Some(&args),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            1000,
            Cancellable::NONE,
        )
        .unwrap();
    assert_eq!(reply.get::<(u32,)>(), Some((1,)));
}

// Both instances offer the same grove. Tag their announcements so we can tell
// which sender a subscription heard, independently of which received Start.
fn serve(service: &DBusConnection, tag: &'static str) -> Rc<RefCell<Vec<bool>>> {
    let xml = include_str!("../../../../apps/groves/data/dev.alderlinux.Groves1.xml");
    let node = gio::DBusNodeInfo::for_xml(xml).unwrap();
    let info = node.lookup_interface(INTERFACE).unwrap();
    let starts = Rc::new(RefCell::new(Vec::new()));
    let seen = starts.clone();
    service
        .register_object(OBJECT_PATH, &info)
        .method_call(move |conn, _, _, _, method, args, reply| {
            if method != "Start" || args.get::<(String,)>() != Some(("work".into(),)) {
                reply
                    .return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", "unexpected call");
                return;
            }
            seen.borrow_mut().push(
                reply
                    .message()
                    .flags()
                    .contains(DBusMessageFlags::NO_AUTO_START),
            );
            for (signal, row) in [
                ("GroveChanged", (tag, "running", -1).to_variant()),
                ("GroveRemoved", (tag,).to_variant()),
                ("ResourcesChanged", (tag, "", 0u32, 0u64).to_variant()),
            ] {
                conn.emit_signal(None, OBJECT_PATH, INTERFACE, signal, Some(&row))
                    .unwrap();
            }
            reply.return_value(None);
        })
        .build()
        .unwrap();
    starts
}

#[test]
fn pinned_calls_and_subscriptions_never_follow_a_replacement() {
    let bus = TestDBus::new(gio::TestDBusFlags::NONE);
    bus.up();
    glib::MainContext::new().block_on(exercise(&bus));
    bus.down();
}

async fn exercise(bus: &TestDBus) {
    let roots = Roots {
        home: "/home/u".into(),
        groves: "/home/u/Groves".into(),
    };
    let client =
        GroveClient::with_connection(connect(bus), roots).with_autostart(Duration::from_secs(1));
    assert!(matches!(client.pinned(), Err(PortError::Unavailable(_))));

    let old = connect(bus);
    let old_starts = serve(&old, "old");
    own(&old, true);
    let pinned = client.pinned().unwrap();
    let events = Rc::new(RefCell::new(Vec::new()));
    let changes = events.clone();
    let _changes = pinned.watch(Box::new(move |change| {
        changes.borrow_mut().push(match change {
            Change::Changed { name, .. } => format!("changed {name}"),
            Change::Removed(name) => format!("removed {name}"),
        });
    }));
    let resources = events.clone();
    let _resources = pinned.watch_resources(Box::new(move |row| {
        resources
            .borrow_mut()
            .push(format!("resources {}", row.name));
    }));

    let new = connect(bus);
    let new_starts = serve(&new, "new");
    own(&old, false);
    own(&new, true);
    let again = pinned
        .pinned()
        .unwrap()
        .with_autostart(Duration::from_secs(1));
    // Serve the calls on this context while the synchronous client blocks elsewhere.
    let pinned = gio::spawn_blocking(move || {
        let name = GroveName::parse("work").unwrap();
        client.start(&name).unwrap(); // ordinary client follows the name
        pinned.start(&name).unwrap(); // former owner is still connected
        again.start(&name).unwrap();
        pinned
    })
    .await
    .unwrap();
    assert_eq!(*new_starts.borrow(), [false]);
    assert_eq!(*old_starts.borrow(), [true, true]);
    let deadline = Instant::now() + Duration::from_secs(2);
    while events.borrow().len() < 6 {
        assert!(Instant::now() < deadline);
        glib::timeout_future(Duration::from_millis(5)).await;
    }
    assert_eq!(
        *events.borrow(),
        ["changed old", "removed old", "resources old"].repeat(2)
    );

    old.close_sync(Cancellable::NONE).unwrap();
    assert!(matches!(pinned.pinned(), Err(PortError::Unavailable(_))));
    let result = gio::spawn_blocking(move || pinned.start(&GroveName::parse("work").unwrap()))
        .await
        .unwrap();
    assert!(matches!(result, Err(PortError::Unavailable(_))));
    assert_eq!(*new_starts.borrow(), [false]);
}
