//! `SessionGroves` implements Home backup's `GroveSource` over `Groves1` (#570), tested against a
//! service on a private peer-to-peer connection (no bus daemon) answering from `FakeGroves`.

use alder_backup::{GroveRecord, GroveSettings, GroveSource, SourceError};
use alder_backupd::groves::SessionGroves;
use groves_client::GroveClient;
use groves_core::definition::{Definition, Options};
use groves_core::fake::FakeGroves;
use groves_core::location::Roots;
use groves_core::port::{GroveRecords, PortError};
use groves_kernel::{GroveId, GroveName, ImageRef};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, mpsc};

const XML: &str = include_str!("../../../apps/groves/data/dev.alderlinux.Groves1.xml");

fn def(n: u8, name: &str, adopted: bool, options: Options) -> Definition {
    Definition {
        id: GroveId::parse(&format!("{n:02x}").repeat(16)).unwrap(),
        name: GroveName::parse(name).unwrap(),
        image: ImageRef::parse("docker.io/library/alpine:3.21").unwrap(),
        options,
        adopted,
    }
}

/// The service: the three backup methods over a `FakeGroves`, on its own main context.
fn serve(
    context: glib::MainContext,
    stop: Arc<AtomicBool>,
    starting: Arc<AtomicU32>,
    address: mpsc::Sender<String>,
) {
    context
        .with_thread_default(|| {
            let fake = FakeGroves::default().with_definitions(
                vec![
                    def(
                        1,
                        "work",
                        false,
                        Options {
                            cpu_limit: Some(2),
                            ..Options::default()
                        },
                    ),
                    def(2, "adopted-box", true, Options::default()),
                ],
                vec!["/.config/groves/groves.json".to_owned()],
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
            let kept: Rc<RefCell<Vec<gio::DBusConnection>>> = Rc::default();
            let keep = kept.clone();
            server.connect_new_connection(move |_, conn| {
                let fake = fake.clone();
                let starting = starting.clone();
                let registered = conn
                    .register_object("/dev/alderlinux/Groves", &info)
                    .method_call(move |_, _, _, _, method, params, invocation| {
                        // A Groves that owns its name but has not exported its object yet.
                        let waiting = starting
                            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                            .is_ok();
                        if waiting {
                            invocation.return_dbus_error(
                                "org.freedesktop.DBus.Error.UnknownMethod",
                                "No such interface \u{201c}dev.alderlinux.Groves1\u{201d} on object at path /dev/alderlinux/Groves",
                            );
                        } else {
                            answer(&fake, method, &params, invocation);
                        }
                    })
                    .build();
                if registered.is_ok() {
                    keep.borrow_mut().push(conn.clone());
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

fn answer(
    fake: &FakeGroves,
    method: &str,
    params: &glib::Variant,
    invocation: gio::DBusMethodInvocation,
) {
    use glib::prelude::ToVariant;
    match method {
        "Definitions" => {
            let rows: Vec<(String, String, String)> = fake
                .definitions()
                .unwrap()
                .into_iter()
                .map(|r| (r.name, r.image, r.settings.to_string()))
                .collect();
            invocation.return_value(Some(&(rows,).to_variant()));
        }
        "LeaveOut" => {
            invocation.return_value(Some(&(fake.leave_out().unwrap(),).to_variant()));
        }
        "List" => {
            let rows: Vec<(String, String, String, i32, bool)> = fake
                .definitions()
                .unwrap()
                .into_iter()
                .map(|r| {
                    // A grove whose image cannot be pulled ends in error, as in the real service.
                    let state = if r.image.contains("unreachable") {
                        "error"
                    } else {
                        "running"
                    };
                    (r.name, r.image, state.to_owned(), 0, false)
                })
                .collect();
            invocation.return_value(Some(&(rows,).to_variant()));
        }
        "Rebuild" => {
            let (name, image, settings) = params.get::<(String, String, String)>().unwrap();
            let record = groves_core::record::Record {
                name,
                image,
                settings: serde_json::from_str(&settings).unwrap(),
            };
            match fake.rebuild(&record) {
                Ok(()) => invocation.return_value(None),
                Err(PortError::NameTaken(n)) => invocation.return_dbus_error(
                    "dev.alderlinux.Groves1.Error.NameTaken",
                    &format!("a grove called {n} exists"),
                ),
                Err(e) => invocation
                    .return_dbus_error("dev.alderlinux.Groves1.Error.Refused", &e.to_string()),
            }
        }
        other => invocation.return_dbus_error(
            "org.freedesktop.DBus.Error.UnknownMethod",
            &format!("no method {other}"),
        ),
    }
}

fn record(name: &str, version: u32) -> GroveRecord {
    GroveRecord {
        name: alder_fileops::Name::new(name).unwrap(),
        image: "docker.io/library/fedora:42".to_owned(),
        settings: GroveSettings::new(
            json!({"version": version, "options": {"own_home": true, "share_projects": true,
            "default_for_tabs": false, "cpu_limit": 4, "memory_limit": null}}),
        ),
    }
}

fn peer_source(address: String, autostart: Option<std::time::Duration>) -> SessionGroves {
    SessionGroves::with(move || {
        let connection = gio::DBusConnection::for_address_sync(
            &address,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT,
            None,
            gio::Cancellable::NONE,
        )
        .map_err(|e| PortError::Unavailable(e.to_string()))?;
        let client = GroveClient::with_peer_connection(
            connection,
            Roots {
                home: "/home/u".into(),
                groves: "/home/u/Groves".into(),
            },
        );
        Ok(match autostart {
            Some(patience) => client.with_autostart(patience),
            None => client,
        })
    })
}

#[test]
fn backup_reads_and_rebuilds_groves_over_the_interface() {
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let context = glib::MainContext::new();
    let service = {
        let (stop, context) = (stop.clone(), context.clone());
        std::thread::spawn(move || serve(context, stop, Arc::new(AtomicU32::new(0)), tx))
    };
    let address = rx.recv().unwrap();
    let source = peer_source(address, None);

    // The grove Groves made is a record; the adopted box is not.
    let records = GroveSource::records(&source).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].name.as_str(), "work");
    assert_eq!(records[0].settings.json()["options"]["cpu_limit"], 2);
    assert_eq!(records[0].settings.json()["version"], 1);

    // What backup is asked to skip, as paths under Home; a grove's home is not among them.
    let left_out = GroveSource::leave_out(&source).unwrap();
    assert_eq!(left_out.len(), 1);
    assert!(!format!("{:?}", left_out[0]).contains("Groves"));

    // A name in use is refused, and nothing changes.
    assert_eq!(
        GroveSource::rebuild(&source, &record("work", 1)),
        Err(SourceError::NameTaken(
            alder_fileops::Name::new("work").unwrap()
        ))
    );
    assert_eq!(GroveSource::records(&source).unwrap().len(), 1);

    // A new name is rebuilt with its settings; rebuilding it again is refused.
    GroveSource::rebuild(&source, &record("rebuilt", 1)).unwrap();
    let after = GroveSource::records(&source).unwrap();
    assert_eq!(after.len(), 2);
    let rebuilt = after.iter().find(|r| r.name.as_str() == "rebuilt").unwrap();
    assert_eq!(rebuilt.settings.json()["options"]["cpu_limit"], 4);
    assert!(matches!(
        GroveSource::rebuild(&source, &record("rebuilt", 1)),
        Err(SourceError::NameTaken(_))
    ));

    // Rebuilt means it came up: a grove whose image cannot be pulled ends in error in Groves, and
    // that is a failure however `Rebuild` answered (#842).
    let mut unpullable = record("badbox", 1);
    unpullable.image = "unreachable.invalid/nothing/img:1".to_owned();
    match GroveSource::rebuild(&source, &unpullable) {
        Err(SourceError::Failed(words)) => assert!(words.contains("could not create"), "{words}"),
        other => panic!("{other:?}"),
    }
    GroveSource::rebuild(&source, &record("afterwards", 1)).unwrap();

    // A record newer than Groves reads, or a name that is a path, is refused in Groves' words.
    assert!(matches!(
        GroveSource::rebuild(&source, &record("newer", 2)),
        Err(SourceError::Failed(_))
    ));
    assert!(matches!(
        GroveSource::rebuild(&source, &record("a b", 1)),
        Err(SourceError::Failed(_)) | Err(SourceError::NameTaken(_))
    ));
    assert_eq!(GroveSource::records(&source).unwrap().len(), 4);

    stop.store(true, Ordering::Relaxed);
    context.wakeup();
    drop(source);
    service.join().unwrap();
}

/// Home backup starts Groves and waits for it (#705): a Groves that is not ready yet answers its
/// first calls with "No such interface"; a client that waits gets the answer, one that does not is told
/// Groves is unavailable.
#[test]
fn a_client_that_waits_gets_the_answer_of_a_groves_that_is_still_starting() {
    let stop = Arc::new(AtomicBool::new(false));
    let starting = Arc::new(AtomicU32::new(2));
    let (tx, rx) = mpsc::channel();
    let context = glib::MainContext::new();
    let service = {
        let (stop, context, starting) = (stop.clone(), context.clone(), starting.clone());
        std::thread::spawn(move || serve(context, stop, starting, tx))
    };
    let address = rx.recv().unwrap();
    let impatient = peer_source(address.clone(), None);
    // Without patience the first call fails.
    assert!(GroveSource::records(&impatient).is_err());
    assert_eq!(starting.load(Ordering::SeqCst), 1);
    // With it the next tries ride out the rest of the start and the answer comes.
    let patient = peer_source(address, Some(std::time::Duration::from_secs(10)));
    let records = GroveSource::records(&patient).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(starting.load(Ordering::SeqCst), 0);

    stop.store(true, Ordering::Relaxed);
    context.wakeup();
    service.join().unwrap();
}
