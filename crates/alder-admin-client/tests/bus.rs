//! The client against the real `serve` through a private `dbus-daemon`, with the service logic over
//! in-memory ports: the conformance suite, errors across the wire, concurrent async authorisation
//! without main-loop stalls or RefCell panics, and the interface against the XML (AD7).

use std::cell::RefCell;
use std::future::Future;
use std::io::{BufRead, BufReader};
use std::pin::Pin;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::task::{Context, Poll, Waker};
use std::thread;

use alder_admin::{
    Admin, AdminError, AsyncAuthority, AsyncBackend, AsyncService, AuthFuture, Caller,
    FakeAuthority, MemProcesses, Refusal, SignalKind, Verdict, conformance,
};
use alder_admin_client::{BusSignals, CALLS, Client, INTERFACE, OBJECT_PATH, XML, serve};
use alder_proc::{Delivery, Pid, ProcessRef, Signal, Signals, StartTime};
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

#[derive(Clone, Default)]
struct Observed {
    sent: Arc<Mutex<Vec<(u32, SignalKind)>>>,
    journal: Arc<Mutex<Vec<alder_admin::Event>>>,
}

struct SharedProcs {
    inner: MemProcesses,
    sent: Arc<Mutex<Vec<(u32, SignalKind)>>>,
}

impl alder_admin::Processes for SharedProcs {
    fn info(&mut self, pid: u32) -> Result<Option<alder_admin::ProcInfo>, AdminError> {
        self.inner.info(pid)
    }

    fn own_pid(&self) -> u32 {
        self.inner.own_pid()
    }

    fn open(
        &mut self,
        grant: &alder_admin::Granted<alder_admin::EndProcess>,
        pid: u32,
    ) -> Result<Option<(u64, u64)>, AdminError> {
        self.inner.open(grant, pid)
    }

    fn send(
        &mut self,
        grant: &alder_admin::Granted<alder_admin::EndProcess>,
        handle: u64,
        signal: SignalKind,
    ) -> Result<bool, AdminError> {
        let sent = self.inner.send(grant, handle, signal)?;
        if sent {
            self.sent
                .lock()
                .expect("lock")
                .clone_from(&self.inner.sent().to_vec());
        }
        Ok(sent)
    }
}

struct SharedJournal(Arc<Mutex<Vec<alder_admin::Event>>>);

impl alder_admin::Journal for SharedJournal {
    fn record(&mut self, event: alder_admin::Event) {
        self.0.lock().expect("lock").push(event);
    }
}

struct Rig {
    client: Client,
    observed: Observed,
    connection: gio::DBusConnection,
    name: String,
}

fn rig_with<A, F>(address: &str, make_auth: F) -> Rig
where
    A: AsyncAuthority + 'static,
    F: FnOnce() -> A + Send + 'static,
{
    let name = format!(
        "dev.alderlinux.AdminTest{}",
        NEXT.fetch_add(1, Ordering::SeqCst)
    );
    let observed = Observed::default();
    let (tx, rx) = mpsc::channel();
    let (addr, served_name, obs) = (address.to_owned(), name.clone(), observed.clone());
    thread::spawn(move || {
        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| {
            let conn = bus_connection(&addr);
            let mut procs = MemProcesses::new(999);
            procs.add(500, 77, "packagekitd", false);
            procs.add(501, 88, "otherd", false);
            let backend: Rc<dyn AsyncBackend> = Rc::new(AsyncService::new(
                SharedProcs {
                    inner: procs,
                    sent: obs.sent,
                },
                make_auth(),
                SharedJournal(obs.journal),
            ));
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
        observed,
        connection,
        name,
    }
}

fn rig(address: &str, authority: FakeAuthority) -> Rig {
    rig_with(address, move || RefCell::new(authority))
}

fn yes() -> FakeAuthority {
    FakeAuthority::saying(Verdict::Yes)
}

#[test]
fn the_client_passes_the_conformance_suite() {
    let (_d, address) = start_daemon();
    let mut r = rig(&address, yes());
    assert_eq!(conformance::admin(&mut r.client, 500, 77), Ok(()));
}

#[test]
fn errors_cross_the_wire_as_themselves() {
    let (_d, address) = start_daemon();
    let mut denied = rig(&address, FakeAuthority::saying(Verdict::No));
    assert_eq!(
        denied.client.signal(500, 77, SignalKind::Kill),
        Err(AdminError::NotAuthorized)
    );
    let mut r = rig(&address, yes());
    assert_eq!(
        r.client.signal(1, 1, SignalKind::Kill),
        Err(AdminError::Refused(Refusal::ProtectedProcess))
    );
    assert_eq!(r.client.signal(500, 78, SignalKind::Kill), Ok(false));
    assert_eq!(r.client.signal(500, 77, SignalKind::Terminate), Ok(true));
    assert_eq!(
        *r.observed.sent.lock().expect("lock"),
        vec![(500, SignalKind::Terminate)]
    );
}

#[test]
fn the_caller_is_the_bus_peer_and_polkit_is_asked_about_it() {
    let (_d, address) = start_daemon();
    let mut r = rig(&address, yes());
    r.client
        .signal(500, 77, SignalKind::Terminate)
        .expect("signal");
    let journal = r.observed.journal.lock().expect("lock");
    let alder_admin::Event::Signal { caller, .. } = &journal[0];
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

// ---- Concurrent async Polkit without main-loop stall or RefCell panic -----------------------

struct GateState {
    result: Option<Result<Verdict, AdminError>>,
    waker: Option<Waker>,
}

#[derive(Clone)]
struct Gate(Arc<Mutex<GateState>>);

impl Gate {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(GateState {
            result: None,
            waker: None,
        })))
    }

    fn resolve(&self, verdict: Result<Verdict, AdminError>) {
        let mut s = self.0.lock().expect("lock");
        s.result = Some(verdict);
        if let Some(w) = s.waker.take() {
            w.wake();
        }
    }
}

impl Future for Gate {
    type Output = Result<Verdict, AdminError>;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut s = self.0.lock().expect("lock");
        if let Some(res) = s.result.take() {
            Poll::Ready(res)
        } else {
            s.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

struct GatedAuthority {
    first_gate: Gate,
    first_started: mpsc::Sender<String>,
    calls: AtomicU32,
}

impl AsyncAuthority for GatedAuthority {
    fn check(&self, _caller: Caller, _action_id: &'static str, message: String) -> AuthFuture {
        let n = self.calls.fetch_add(1, Ordering::SeqCst);
        if n == 0 {
            let _ = self.first_started.send(message);
            Box::pin(self.first_gate.clone())
        } else {
            Box::pin(std::future::ready(Ok(Verdict::Yes)))
        }
    }
}

#[test]
fn concurrent_calls_do_not_stall_main_loop_or_panic_refcell() {
    let (_d, address) = start_daemon();
    let gate = Gate::new();
    let gate_for_auth = gate.clone();
    let (started_tx, started_rx) = mpsc::channel();
    let r = rig_with(&address, move || GatedAuthority {
        first_gate: gate_for_auth,
        first_started: started_tx,
        calls: AtomicU32::new(0),
    });

    // Call 1 suspends inside Polkit authorisation.
    let addr1 = address.clone();
    let name1 = r.name.clone();
    let handle1 = thread::spawn(move || {
        let mut c = Client::with_connection(bus_connection(&addr1), &name1);
        c.signal(500, 77, SignalKind::Terminate)
    });

    assert_eq!(
        started_rx.recv().expect("call 1 reached polkit"),
        "End packagekitd"
    );

    // While call 1 is waiting for Polkit, the main loop still answers Version immediately...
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
            2_000,
            gio::Cancellable::NONE,
        )
        .expect("Version property must not stall behind Polkit");
    assert_eq!(
        v.child_value(0).as_variant().and_then(|x| x.get::<u32>()),
        Some(1)
    );

    // ...and a second concurrent SignalProcess completes immediately without RefCell panic.
    let mut client2 = Client::with_connection(bus_connection(&address), &r.name);
    assert_eq!(client2.signal(501, 88, SignalKind::Kill), Ok(true));

    // Now resolve call 1's Polkit check with No.
    gate.resolve(Ok(Verdict::No));
    assert_eq!(
        handle1.join().expect("join"),
        Err(AdminError::NotAuthorized)
    );
    assert_eq!(
        *r.observed.sent.lock().expect("lock"),
        vec![(501, SignalKind::Kill)]
    );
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
fn ad7_one_method() {
    // What is served, as the bus introspects it, declares what the XML declares: SignalProcess,
    // the Version property, and nothing else.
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
            "property Version u",
        ]
    );
    let node = gio::DBusNodeInfo::for_xml(XML).expect("xml");
    let info = node.lookup_interface(INTERFACE).expect("interface");
    assert!(info.lookup_method("SignalProcess").is_some());
    assert!(info.lookup_method("WriteFile").is_none());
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
    // Calls to methods the interface does not have are refused by the bus library, not served.
    for absent in ["WriteFile", "ReadFile"] {
        assert!(
            r.connection
                .call_sync(
                    Some(&r.name),
                    OBJECT_PATH,
                    INTERFACE,
                    absent,
                    None,
                    None,
                    gio::DBusCallFlags::NONE,
                    5_000,
                    gio::Cancellable::NONE
                )
                .is_err()
        );
    }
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
