//! The client against the real `serve` through a private `dbus-daemon`, with the service logic over
//! in-memory ports: the suite every `Admin` passes, the errors across the wire, the 8 MiB bound
//! through a real descriptor, and the interface against the XML (AD7).

use std::cell::RefCell;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use alder_admin::{
    Admin, AdminError, Backend, Caller, FakeAuthority, Hash, MAX_BYTES, MemJournal, MemProcesses,
    MemTree, Node, Refusal, Service, SignalKind, Verdict, conformance,
};
use alder_admin_client::{BusSignals, CALLS, Client, INTERFACE, OBJECT_PATH, XML, serve};
use alder_proc::{Delivery, Pid, ProcessRef, Signal, Signals, StartTime};
use glib::prelude::ToVariant;

type Svc = Service<MemTree, MemProcesses, FakeAuthority, MemJournal>;

struct Shared(Arc<Mutex<Svc>>);

impl Backend for Shared {
    fn write_file(&mut self, c: &Caller, p: &str, e: &str, b: &[u8]) -> Result<String, AdminError> {
        self.0.lock().expect("lock").write_file(c, p, e, b)
    }
    fn signal_process(
        &mut self,
        c: &Caller,
        pid: u32,
        s: u64,
        sig: &str,
    ) -> Result<bool, AdminError> {
        self.0.lock().expect("lock").signal_process(c, pid, s, sig)
    }
}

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

struct Rig {
    client: Client,
    service: Arc<Mutex<Svc>>,
    connection: gio::DBusConnection,
    name: String,
}

fn rig(address: &str, authority: FakeAuthority) -> Rig {
    let name = format!(
        "dev.alderlinux.AdminTest{}",
        NEXT.fetch_add(1, Ordering::SeqCst)
    );
    let mut procs = MemProcesses::new(999);
    procs.add(500, 77, "packagekitd", false);
    let service = Arc::new(Mutex::new(Service::new(
        MemTree::new(),
        procs,
        authority,
        MemJournal::default(),
    )));
    let (tx, rx) = mpsc::channel();
    let (addr, served_name, shared) = (address.to_owned(), name.clone(), Arc::clone(&service));
    thread::spawn(move || {
        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| {
            let conn = bus_connection(&addr);
            let backend: Rc<RefCell<dyn Backend>> = Rc::new(RefCell::new(Shared(shared)));
            let exported = serve(&conn, backend, None).expect("serve");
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
    let connection = bus_connection(address);
    Rig {
        client: Client::with_connection(connection.clone(), &name),
        service,
        connection,
        name,
    }
}

fn yes() -> FakeAuthority {
    FakeAuthority::saying(Verdict::Yes)
}

#[test]
fn the_client_passes_the_conformance_suite() {
    let (_d, address) = start_daemon();
    let mut r = rig(&address, yes());
    let service = Arc::clone(&r.service);
    let read = move |name: &str| match service
        .lock()
        .expect("lock")
        .tree
        .node(&["alder-conformance", name])
    {
        Some(Node::File { bytes, .. }) => Some(bytes.clone()),
        _ => None,
    };
    assert_eq!(conformance::admin(&mut r.client, read), Ok(()));
}

#[test]
fn errors_cross_the_wire_as_themselves() {
    let (_d, address) = start_daemon();
    let mut denied = rig(&address, FakeAuthority::saying(Verdict::No));
    assert_eq!(
        denied.client.write_file("/etc/x", "", b"1"),
        Err(AdminError::NotAuthorized)
    );
    assert_eq!(
        denied.client.signal(500, 77, SignalKind::Kill),
        Err(AdminError::NotAuthorized)
    );
    let mut r = rig(&address, yes());
    for (path, why) in [
        ("/usr/x", Refusal::OutsideEtc),
        ("/etc/a/../x", Refusal::BadPath),
    ] {
        assert_eq!(
            r.client.write_file(path, "", b"1"),
            Err(AdminError::Refused(why))
        );
    }
    assert_eq!(
        r.client.signal(1, 1, SignalKind::Kill),
        Err(AdminError::Refused(Refusal::ProtectedProcess))
    );
    assert_eq!(r.client.signal(500, 78, SignalKind::Kill), Ok(false));
    assert_eq!(r.client.signal(500, 77, SignalKind::Terminate), Ok(true));
    assert_eq!(
        r.service.lock().expect("lock").procs.sent(),
        &[(500, SignalKind::Terminate)]
    );
}

#[test]
fn at_most_8_mib_cross_through_the_descriptor() {
    let (_d, address) = start_daemon();
    let mut r = rig(&address, yes());
    let exact = vec![b'x'; MAX_BYTES];
    assert_eq!(
        r.client.write_file("/etc/big", "", &exact),
        Ok(Hash::of(&exact).as_str().to_owned())
    );
    let over = vec![b'x'; MAX_BYTES + 1];
    assert_eq!(
        r.client.write_file("/etc/bigger", "", &over),
        Err(AdminError::Refused(Refusal::TooLarge))
    );
    assert!(
        r.service
            .lock()
            .expect("lock")
            .tree
            .node(&["bigger"])
            .is_none()
    );
}

#[test]
fn the_caller_is_the_bus_peer_and_polkit_is_asked_about_it() {
    let (_d, address) = start_daemon();
    let mut r = rig(&address, yes());
    r.client.write_file("/etc/who", "", b"1").expect("write");
    let s = r.service.lock().expect("lock");
    let alder_admin::Event::Write { caller, .. } = &s.journal.0[0] else {
        panic!("no event");
    };
    assert!(caller.bus_name.starts_with(':'));
    assert_eq!(caller.pid, Some(std::process::id()));
    assert!(caller.uid.is_some());
}

#[test]
fn bus_signals_is_alder_procs_signals() {
    let (_d, address) = start_daemon();
    let r = rig(&address, yes());
    let mut signals = BusSignals::new(r.client);
    let live = ProcessRef::new(Pid::new(500), StartTime::new(77));
    let reused = ProcessRef::new(Pid::new(500), StartTime::new(78));
    assert_eq!(
        alder_proc::conformance::signals(&mut signals, live, reused),
        Ok(())
    );
    assert_eq!(signals.send(live, Signal::Kill), Ok(Delivery::Sent));
}

// ---- AD7 -------------------------------------------------------------------------------------

/// The interface's shape: every method, argument, property and signal as `kind name type`,
/// comments and argument names left out, so two documents compare by what they declare.
fn shape(xml: &str) -> Vec<String> {
    let mut text = xml.to_owned();
    while let Some(start) = text.find("<!--") {
        let end = text[start..]
            .find("-->")
            .map_or(text.len(), |e| start + e + 3);
        text.replace_range(start..end, "");
    }
    let attr = |tag: &str, key: &str| {
        let pat = format!("{key}=\"");
        tag.find(&pat).map(|i| {
            let rest = &tag[i + pat.len()..];
            rest[..rest.find('"').unwrap_or(rest.len())].to_owned()
        })
    };
    let mut out = Vec::new();
    for tag in text.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        let kind = tag.split_whitespace().next().unwrap_or("");
        match kind {
            "method" | "signal" | "property" | "interface" => out.push(format!(
                "{kind} {} {}",
                attr(tag, "name").unwrap_or_default(),
                attr(tag, "type").unwrap_or_default()
            )),
            "arg" => out.push(format!(
                "arg {} {}",
                attr(tag, "direction").unwrap_or_else(|| "in".to_owned()),
                attr(tag, "type").unwrap_or_default()
            )),
            _ => {}
        }
    }
    out
}

#[test]
fn ad7_two_methods() {
    // What is served, as the bus introspects it, declares what the XML declares: two methods, the
    // Version property, and nothing else.
    let (_d, address) = start_daemon();
    let r = rig(&address, yes());
    let reply = r
        .connection
        .call_sync(
            Some(&r.name),
            OBJECT_PATH,
            "org.freedesktop.DBus.Introspectable",
            "Introspect",
            None,
            None,
            gio::DBusCallFlags::NONE,
            5_000,
            gio::Cancellable::NONE,
        )
        .expect("introspect");
    let served_xml = reply.child_value(0).get::<String>().expect("xml");
    let mine = |all: Vec<String>| {
        // Only the interface under test (introspection adds the standard ones).
        let start = all
            .iter()
            .position(|l| l.starts_with(&format!("interface {INTERFACE}")))
            .expect("interface");
        let rest: Vec<String> = all[start + 1..].to_vec();
        let end = rest
            .iter()
            .position(|l| l.starts_with("interface "))
            .unwrap_or(rest.len());
        // Each declaration with its arguments, in a fixed order (introspection lists methods first).
        let mut groups: Vec<Vec<String>> = Vec::new();
        for l in &rest[..end] {
            match (l.starts_with("arg "), groups.last_mut()) {
                (true, Some(g)) => g.push(l.clone()),
                _ => groups.push(vec![l.clone()]),
            }
        }
        groups.sort();
        groups.concat()
    };
    assert_eq!(mine(shape(&served_xml)), mine(shape(XML)));
    assert_eq!(
        mine(shape(XML)),
        vec![
            "method SignalProcess ",
            "arg in u",
            "arg in t",
            "arg in s",
            "arg out b",
            "method WriteFile ",
            "arg in s",
            "arg in s",
            "arg in h",
            "arg out s",
            "property Version u",
        ]
    );
    let node = gio::DBusNodeInfo::for_xml(XML).expect("xml");
    let info = node.lookup_interface(INTERFACE).expect("interface");
    assert!(
        info.lookup_method("WriteFile").is_some() && info.lookup_method("SignalProcess").is_some()
    );
    assert!(info.lookup_signal("Anything").is_none());
    // The property says 1.
    let v = r
        .connection
        .call_sync(
            Some(&r.name),
            OBJECT_PATH,
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&(INTERFACE, "Version").to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            5_000,
            gio::Cancellable::NONE,
        )
        .expect("get");
    assert_eq!(
        v.child_value(0).as_variant().and_then(|x| x.get::<u32>()),
        Some(1)
    );
    // A call to a method the interface does not have is refused by the bus library, not served.
    assert!(
        r.connection
            .call_sync(
                Some(&r.name),
                OBJECT_PATH,
                INTERFACE,
                "ReadFile",
                None,
                None,
                gio::DBusCallFlags::NONE,
                5_000,
                gio::Cancellable::NONE
            )
            .is_err()
    );
}

#[test]
fn ad7_the_client_calls_what_the_xml_says() {
    let shape = shape(XML);
    for (name, ins, outs) in CALLS {
        let want: Vec<String> = ins
            .chars()
            .map(|c| format!("arg in {c}"))
            .chain(outs.chars().map(|c| format!("arg out {c}")))
            .collect();
        let at = shape
            .iter()
            .position(|l| l.starts_with(&format!("method {name} ")))
            .unwrap_or_else(|| panic!("the client calls {name}, which the XML does not have"));
        let args: Vec<String> = shape[at + 1..]
            .iter()
            .take_while(|l| l.starts_with("arg "))
            .cloned()
            .collect();
        assert_eq!(args, want, "{name}");
    }
    assert_eq!(
        shape.iter().filter(|l| l.starts_with("method ")).count(),
        CALLS.len(),
        "the XML has a method the client never calls"
    );
}
