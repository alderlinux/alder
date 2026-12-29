//! The real process table and real async Polkit client, under the same service logic the
//! in-memory ones run: a signal through a `pidfd` to a real child (AD6), refusal of protected
//! processes, and concurrent async `CheckAuthorization` calls against a mock `PolicyKit1` daemon
//! on a private `dbus-daemon`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;

use alder_admin::{
    Admin, AdminError, AsyncBackend, AsyncService, Backend, Caller, FakeAuthority, MemJournal,
    Refusal, Service, SignalKind, Verdict,
};
use alder_admin_client::{Client, INTERFACE, OBJECT_PATH, serve};
use alder_admind::{Polkit, RealProcs, TracingJournal};
use glib::prelude::ToVariant;

type Real = Service<RealProcs, FakeAuthority, MemJournal>;

fn service() -> Real {
    Service::new(
        RealProcs::new("/proc"),
        FakeAuthority::saying(Verdict::Yes),
        MemJournal::default(),
    )
}

fn caller() -> Caller {
    Caller {
        bus_name: ":1.1".to_owned(),
        uid: Some(1000),
        pid: Some(1),
    }
}

fn start_time(pid: u32) -> u64 {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).expect("stat");
    alder_admin::parse_stat(&stat).expect("parse").start
}

#[test]
fn ad6_a_real_child_is_ended_through_its_handle_and_a_reused_pid_is_not() {
    let mut s = service();
    let mut child = Command::new("sleep").arg("60").spawn().expect("sleep");
    let (pid, start) = (child.id(), start_time(child.id()));
    // Another start time is another process: nothing is sent.
    assert_eq!(
        s.signal_process(&caller(), pid, start + 1, "kill"),
        Ok(false)
    );
    assert!(
        child.try_wait().expect("wait").is_none(),
        "a reused pid was signalled"
    );
    // The process named is ended.
    assert_eq!(
        s.signal_process(&caller(), pid, start, "terminate"),
        Ok(true)
    );
    let status = child.wait().expect("wait");
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&status),
        Some(15)
    );
    // It is gone now: nothing to send to.
    assert_eq!(s.signal_process(&caller(), pid, start, "kill"), Ok(false));
}

#[test]
fn pid_1_the_helper_and_kernel_threads_are_never_signalled() {
    let mut s = service();
    let own = std::process::id();
    for pid in [0, 1, own] {
        assert_eq!(
            s.signal_process(&caller(), pid, 1, "kill"),
            Err(AdminError::Refused(Refusal::ProtectedProcess)),
            "pid {pid}"
        );
    }
    // pid 2 is `kthreadd` on a real host; in a container's pid namespace it may not exist.
    if let Ok(text) = fs::read_to_string("/proc/2/stat")
        && alder_admin::parse_stat(&text).is_some_and(|i| i.kernel_thread)
    {
        assert_eq!(
            s.signal_process(&caller(), 2, 2, "kill"),
            Err(AdminError::Refused(Refusal::ProtectedProcess))
        );
    }
    assert!(
        s.authority.asked().is_empty(),
        "somebody was asked about a refused process"
    );
}

// ---- Real async Polkit over a private dbus-daemon --------------------------------------------

const MOCK_POLKIT_XML: &str = r#"<node>
  <interface name="org.freedesktop.PolicyKit1.Authority">
    <method name="CheckAuthorization">
      <arg name="subject" type="(sa{sv})" direction="in"/>
      <arg name="action_id" type="s" direction="in"/>
      <arg name="details" type="a{ss}" direction="in"/>
      <arg name="flags" type="u" direction="in"/>
      <arg name="cancellation_id" type="s" direction="in"/>
      <arg name="result" type="(bba{ss})" direction="out"/>
    </method>
  </interface>
</node>"#;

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

#[test]
fn async_polkit_does_not_block_main_loop_or_panic_on_concurrent_calls() {
    let (_d, address) = start_daemon();

    // 1. Start a mock org.freedesktop.PolicyKit1 that holds the first CheckAuthorization
    //    until released, while immediately approving subsequent calls.
    let (polkit_ready_tx, polkit_ready_rx) = mpsc::channel();
    let (first_seen_tx, first_seen_rx) = mpsc::channel::<(String, String)>();
    let (release_tx, release_rx) = mpsc::channel::<bool>();
    let addr_polkit = address.clone();
    thread::spawn(move || {
        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| {
            let conn = bus_connection(&addr_polkit);
            let node = gio::DBusNodeInfo::for_xml(MOCK_POLKIT_XML).expect("polkit xml");
            let iface = node
                .lookup_interface("org.freedesktop.PolicyKit1.Authority")
                .expect("iface");
            let held: Rc<RefCell<Option<gio::DBusMethodInvocation>>> = Rc::new(RefCell::new(None));
            let held_in_cb = Rc::clone(&held);
            let count = Rc::new(RefCell::new(0u32));
            let _reg = conn
                .register_object("/org/freedesktop/PolicyKit1/Authority", &iface)
                .method_call(move |_conn, _sender, _path, _iface, method, params, inv| {
                    assert_eq!(method, "CheckAuthorization");
                    let action_id = params.child_value(1).get::<String>().expect("action_id");
                    let details = params
                        .child_value(2)
                        .get::<HashMap<String, String>>()
                        .expect("details");
                    let msg = details.get("polkit.message").cloned().unwrap_or_default();
                    let mut n = count.borrow_mut();
                    *n += 1;
                    if *n == 1 {
                        *held_in_cb.borrow_mut() = Some(inv);
                        first_seen_tx.send((action_id, msg)).expect("send first");
                    } else {
                        let empty: HashMap<String, String> = HashMap::new();
                        let reply = ((true, false, empty),).to_variant();
                        inv.return_value(Some(&reply));
                    }
                })
                .build()
                .expect("register mock polkit");
            conn.call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "RequestName",
                Some(&("org.freedesktop.PolicyKit1", 0u32).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                5_000,
                gio::Cancellable::NONE,
            )
            .expect("RequestName polkit");
            // Wait off-thread for release_tx, then complete the held invocation on this context.
            let held_for_release = Rc::clone(&held);
            ctx.spawn_local(async move {
                if let Ok(Ok(authorised)) = gio::spawn_blocking(move || release_rx.recv()).await
                    && let Some(inv) = held_for_release.borrow_mut().take()
                {
                    let empty: HashMap<String, String> = HashMap::new();
                    let reply = ((authorised, false, empty),).to_variant();
                    inv.return_value(Some(&reply));
                }
            });
            polkit_ready_tx.send(()).expect("polkit ready");
            glib::MainLoop::new(Some(&ctx), false).run();
        })
        .expect("context");
    });
    polkit_ready_rx.recv().expect("polkit ready");

    // 2. Start alder-admind's real AsyncService + Polkit + RealProcs + serve on the private bus.
    let service_name = "dev.alderlinux.AdminRealAsyncTest";
    let (svc_ready_tx, svc_ready_rx) = mpsc::channel();
    let addr_svc = address.clone();
    thread::spawn(move || {
        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| {
            let conn = bus_connection(&addr_svc);
            let backend: Rc<dyn AsyncBackend> = Rc::new(AsyncService::new(
                RealProcs::new("/proc"),
                Polkit::new(conn.clone()),
                TracingJournal,
            ));
            let exported = serve(&conn, backend, None).expect("serve");
            conn.call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "RequestName",
                Some(&(service_name, 0u32).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                5_000,
                gio::Cancellable::NONE,
            )
            .expect("RequestName admin");
            svc_ready_tx.send(()).expect("svc ready");
            glib::MainLoop::new(Some(&ctx), false).run();
            drop(exported);
        })
        .expect("context");
    });
    svc_ready_rx.recv().expect("svc ready");

    // 3. Spawn two real child processes.
    let mut child1 = Command::new("sleep").arg("60").spawn().expect("sleep 1");
    let mut child2 = Command::new("sleep").arg("60").spawn().expect("sleep 2");
    let (pid1, start1) = (child1.id(), start_time(child1.id()));
    let (pid2, start2) = (child2.id(), start_time(child2.id()));

    // 4. Send call 1 (held inside Polkit CheckAuthorization).
    let addr_c1 = address.clone();
    let call1 = thread::spawn(move || {
        let mut c = Client::with_connection(bus_connection(&addr_c1), service_name);
        c.signal(pid1, start1, SignalKind::Terminate)
    });

    let (action_id, msg) = first_seen_rx.recv().expect("call 1 reached mock polkit");
    assert_eq!(action_id, "dev.alderlinux.admin.end-process");
    assert_eq!(msg, "End sleep");

    // 5. While call 1 is waiting on Polkit, Version property responds immediately...
    let probe = bus_connection(&address);
    let version = probe
        .call_sync(
            Some(service_name),
            OBJECT_PATH,
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&(INTERFACE, "Version").to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            2_000,
            gio::Cancellable::NONE,
        )
        .expect("Version must respond while Polkit CheckAuthorization is pending");
    assert_eq!(
        version
            .child_value(0)
            .as_variant()
            .and_then(|x| x.get::<u32>()),
        Some(1)
    );

    // 6. ...and concurrent call 2 completes immediately and terminates child2.
    let mut c2 = Client::with_connection(bus_connection(&address), service_name);
    assert_eq!(c2.signal(pid2, start2, SignalKind::Terminate), Ok(true));
    let status2 = child2.wait().expect("wait child2");
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&status2),
        Some(15)
    );

    // 7. Release call 1 as denied; child1 must still be alive.
    release_tx.send(false).expect("release");
    assert_eq!(call1.join().expect("join"), Err(AdminError::NotAuthorized));
    assert!(child1.try_wait().expect("try_wait").is_none());

    // Cleanup child1.
    let _ = child1.kill();
    let _ = child1.wait();
}
