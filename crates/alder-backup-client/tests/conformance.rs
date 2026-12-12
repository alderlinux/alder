//! The client passes the same suite as `FakeBackup`: a client and a served `FakeBackup` talk
//! through a private `dbus-daemon`, and the suite runs through the wire.

use std::cell::RefCell;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;

use alder_backup::fake::{FakeBackup, Fixture};
use alder_backup::{Backup, conformance};
use alder_backup_client::{Client, serve};
use glib::prelude::ToVariant;

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

fn start_daemon() -> (Daemon, String) {
    let mut child = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .spawn()
        .expect("dbus-daemon is needed for this test");
    let mut line = String::new();
    BufReader::new(child.stdout.take().expect("stdout"))
        .read_line(&mut line)
        .expect("address");
    (Daemon(child), line.trim().to_owned())
}

fn bus_connection(address: &str) -> gio::DBusConnection {
    gio::DBusConnection::for_address_sync(
        address,
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
            | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None::<&gio::DBusAuthObserver>,
        gio::Cancellable::NONE,
    )
    .expect("connect to the private bus")
}

static NEXT: AtomicU32 = AtomicU32::new(0);

/// Serves a fresh `FakeBackup` on its own thread and bus name, and returns the client for it.
fn connect(address: &str, fixture: Fixture) -> Client {
    let name = format!(
        "dev.alderlinux.BackupTest{}",
        NEXT.fetch_add(1, Ordering::SeqCst)
    );
    let (tx, rx) = mpsc::channel();
    let (address_owned, served_name) = (address.to_owned(), name.clone());
    thread::spawn(move || {
        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| {
            let conn = bus_connection(&address_owned);
            let backend: Rc<dyn Backup> = Rc::new(FakeBackup::new(fixture));
            let exported = RefCell::new(Some(serve(&conn, backend).expect("serve")));
            conn.call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "RequestName",
                Some(&(served_name.as_str(), 0u32).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                5_000,
                gio::Cancellable::NONE,
            )
            .expect("RequestName");
            tx.send(()).expect("send");
            glib::MainLoop::new(Some(&ctx), false).run();
            drop(exported);
        })
        .expect("context");
    });
    rx.recv().expect("the name was acquired");
    Client::with_connection(bus_connection(address), &name)
}

#[test]
fn the_client_passes_the_conformance_suite() {
    let (_daemon, address) = start_daemon();
    let pump = || {
        // Signals arrive on this thread's default context; give them a moment to come through.
        let ctx = glib::MainContext::default();
        for _ in 0..20 {
            thread::sleep(std::time::Duration::from_millis(5));
            while ctx.iteration(false) {}
        }
    };
    let failures = conformance::run(&|f| Box::new(connect(&address, f)), &pump);
    assert!(failures.is_empty(), "{failures:?}");
}
