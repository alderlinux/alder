//! The client implements `GroveResources` over `Groves1` (#349): a service on a private
//! peer-to-peer connection answers from `FakeGroves`, as the real bridge does from its list.

use groves_client::GroveClient;
use groves_core::conformance;
use groves_core::fake::FakeGroves;
use groves_core::location::Roots;
use groves_core::port::{GroveResources, Groves, PortError, Resources, Row};
use groves_kernel::GroveName;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

/// A served connection and the subscription that keeps announcing changes on it.
type Kept = Vec<(gio::DBusConnection, Box<dyn std::any::Any>)>;

const XML: &str = include_str!("../../../../apps/groves/data/dev.alderlinux.Groves1.xml");

fn row(name: &str, state: &str, is_default: bool) -> Row {
    Row {
        name: name.into(),
        image: "registry.fedoraproject.org/fedora-toolbox:45".into(),
        state: state.into(),
        updates: -1,
        is_default,
    }
}

fn serve(
    context: glib::MainContext,
    stop: Arc<AtomicBool>,
    version: u32,
    address: mpsc::Sender<String>,
) {
    use glib::prelude::ToVariant;
    context
        .with_thread_default(|| {
            let fake = FakeGroves::new(
                "/home/u/Groves",
                &[row("rust", "running", true), row("go", "stopped", false)],
            );
            let node = gio::DBusNodeInfo::for_xml(XML).unwrap();
            let info = node.lookup_interface("dev.alderlinux.Groves1").unwrap();
            let server = gio::DBusServer::new_sync(
                "unix:tmpdir=/tmp",
                gio::DBusServerFlags::AUTHENTICATION_ALLOW_ANONYMOUS,
                &gio::dbus_generate_guid(),
                None::<&gio::DBusAuthObserver>,
                gio::Cancellable::NONE,
            )
            .unwrap();
            let kept: Rc<RefCell<Kept>> = Rc::default();
            let keep = kept.clone();
            server.connect_new_connection(move |_, conn| {
                let fake = fake.clone();
                // What the bridge does: a change of a row is a ResourcesChanged signal.
                let emitter = conn.clone();
                let subscription = fake.watch_resources(Box::new(move |r| {
                    let (name, cgroup, cpu, memory) = r.to_wire();
                    let _ = emitter.emit_signal(
                        None,
                        "/dev/alderlinux/Groves",
                        "dev.alderlinux.Groves1",
                        "ResourcesChanged",
                        Some(&(name, cgroup, cpu, memory).to_variant()),
                    );
                }));
                let served = fake.clone();
                let registered = conn
                    .register_object("/dev/alderlinux/Groves", &info)
                    .method_call(move |_, _, _, _, method, params, invocation| match method {
                        "List" => {
                            let rows: Vec<(String, String, String, i32, bool)> = served
                                .list()
                                .unwrap()
                                .into_iter()
                                .map(|g| {
                                    let state = match g.state {
                                        groves_core::port::GroveState::Running => "running",
                                        _ => "stopped",
                                    };
                                    (
                                        g.name.to_string(),
                                        "registry.fedoraproject.org/fedora-toolbox:45".into(),
                                        state.into(),
                                        -1,
                                        g.is_default,
                                    )
                                })
                                .collect();
                            invocation.return_value(Some(&(rows,).to_variant()));
                        }
                        "Resources" => {
                            let rows: Vec<(String, String, u32, u64)> = served
                                .resources()
                                .unwrap()
                                .iter()
                                .map(Resources::to_wire)
                                .collect();
                            invocation.return_value(Some(&(rows,).to_variant()));
                        }
                        "Start" => {
                            let (name,) = params.get::<(String,)>().unwrap();
                            served.start(&GroveName::parse(&name).unwrap()).unwrap();
                            invocation.return_value(None);
                        }
                        other => invocation.return_dbus_error(
                            "org.freedesktop.DBus.Error.UnknownMethod",
                            &format!("no method {other}"),
                        ),
                    })
                    .property(move |_, _, _, _, _| version.to_variant())
                    .build();
                if registered.is_ok() {
                    keep.borrow_mut()
                        .push((conn.clone(), Box::new(subscription)));
                }
                true
            });
            server.start();
            address.send(server.client_address().to_string()).unwrap();
            while !stop.load(Ordering::Relaxed) {
                context.iteration(true);
            }
            drop(kept);
        })
        .unwrap();
}

struct Service {
    stop: Arc<AtomicBool>,
    context: glib::MainContext,
    thread: Option<std::thread::JoinHandle<()>>,
    client: GroveClient,
}

impl Service {
    fn start(version: u32) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let context = glib::MainContext::new();
        let thread = {
            let (stop, context) = (stop.clone(), context.clone());
            std::thread::spawn(move || serve(context, stop, version, tx))
        };
        let address = rx.recv().unwrap();
        let connection = gio::DBusConnection::for_address_sync(
            &address,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT,
            None,
            gio::Cancellable::NONE,
        )
        .unwrap();
        let client = GroveClient::with_peer_connection(
            connection,
            Roots {
                home: "/home/u".into(),
                groves: "/home/u/Groves".into(),
            },
        );
        Self {
            stop,
            context,
            thread: Some(thread),
            client,
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.context.wakeup();
        if let Some(t) = self.thread.take() {
            t.join().unwrap();
        }
    }
}

#[test]
fn gr1_the_rows_come_over_the_wire_and_pass_the_conformance_suite() {
    let service = Service::start(3);
    assert_eq!(conformance::resources(&service.client), Ok(()));
    let rows = service.client.resources().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].cgroup.is_some(), "rust runs");
    assert!(rows[1].cgroup.is_none(), "go is stopped");
    assert!(rows[0].cpu_limit.is_none() && rows[0].memory_limit.is_none());
}

#[test]
fn a_direct_peer_has_no_bus_owner_to_pin() {
    let service = Service::start(3);
    assert!(matches!(
        service.client.pinned(),
        Err(PortError::Unavailable(_))
    ));
    assert_eq!(service.client.list().unwrap().len(), 2);
}

#[test]
fn a_groves_older_than_version_three_is_unavailable_not_a_refusal() {
    let service = Service::start(2);
    let err = service.client.resources().unwrap_err();
    assert!(matches!(err, PortError::Unavailable(_)), "{err:?}");
}
