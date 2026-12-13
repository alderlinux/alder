//! Home backup asks the real `GroveClient` about groves: a backup's manifest lists them, a restore
//! rebuilds the ones whose name is free and skips the one that is taken, and the file Groves keeps
//! its definitions in is left out. Groves is a service on a private peer-to-peer connection
//! (no bus daemon) answering from `FakeGroves`.

use std::cell::RefCell;
use std::fs;
use std::path::Path as StdPath;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use alder_backup::{Backup, Exclusions, GroveSource, Location, Settings, Status};
use alder_backupd::engine::{Config, Engine};
use alder_backupd::groves::SessionGroves;
use alder_fileops::{FsError, Name, Path, Size, Volume, VolumeId, Volumes};
use glib::prelude::ToVariant;
use groves_client::GroveClient;
use groves_core::definition::{Definition, Options};
use groves_core::fake::FakeGroves;
use groves_core::location::Roots;
use groves_core::port::{GroveRecords, PortError};
use groves_kernel::{GroveId, GroveName, ImageRef};

const XML: &str = include_str!("../../../apps/groves/data/dev.alderlinux.Groves1.xml");
const DEFINITIONS: &str = ".config/groves/groves.json";

struct Drive(Volume);

impl Volumes for Drive {
    fn volumes(&self) -> Result<Vec<Volume>, FsError> {
        Ok(vec![self.0.clone()])
    }
    fn eject(&mut self, id: VolumeId) -> Result<(), FsError> {
        Err(FsError::NoSuchVolume(id))
    }
}

fn def(n: u8, name: &str, adopted: bool) -> Definition {
    Definition {
        id: GroveId::parse(&format!("{n:02x}").repeat(16)).unwrap(),
        name: GroveName::parse(name).unwrap(),
        image: ImageRef::parse("docker.io/library/alpine:3.21").unwrap(),
        options: Options::default(),
        adopted,
    }
}

/// A running Groves: the address to connect to, and how to stop it.
struct Service {
    address: String,
    stop: Arc<AtomicBool>,
    context: glib::MainContext,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Service {
    fn start(definitions: Vec<Definition>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let context = glib::MainContext::new();
        let (tx, rx) = mpsc::channel();
        let thread = {
            let (stop, context) = (stop.clone(), context.clone());
            std::thread::spawn(move || serve(&context, &stop, definitions, &tx))
        };
        Self {
            address: rx.recv().unwrap(),
            stop,
            context,
            thread: Some(thread),
        }
    }

    fn client(&self) -> Result<GroveClient, PortError> {
        let connection = gio::DBusConnection::for_address_sync(
            &self.address,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT,
            None,
            gio::Cancellable::NONE,
        )
        .map_err(|e| PortError::Unavailable(e.to_string()))?;
        Ok(GroveClient::with_peer_connection(
            connection,
            Roots {
                home: "/home/u".into(),
                groves: "/home/u/Groves".into(),
            },
        ))
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = GroveSource::records(&self.client().unwrap())
            .unwrap()
            .into_iter()
            .map(|r| r.name.as_str().to_owned())
            .collect();
        names.sort();
        names
    }

    fn asked_by(&self) -> SessionGroves {
        let address = self.address.clone();
        SessionGroves::with(move || {
            let connection = gio::DBusConnection::for_address_sync(
                &address,
                gio::DBusConnectionFlags::AUTHENTICATION_CLIENT,
                None,
                gio::Cancellable::NONE,
            )
            .map_err(|e| PortError::Unavailable(e.to_string()))?;
            Ok(GroveClient::with_peer_connection(
                connection,
                Roots {
                    home: "/home/u".into(),
                    groves: "/home/u/Groves".into(),
                },
            ))
        })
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

fn serve(
    context: &glib::MainContext,
    stop: &AtomicBool,
    definitions: Vec<Definition>,
    address: &mpsc::Sender<String>,
) {
    context
        .with_thread_default(|| {
            let fake = FakeGroves::default()
                .with_definitions(definitions, vec![format!("/{DEFINITIONS}")]);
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
                let registered = conn
                    .register_object("/dev/alderlinux/Groves", &info)
                    .method_call(move |_, _, _, _, method, params, invocation| {
                        answer(&fake, method, &params, invocation);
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
        "LeaveOut" => invocation.return_value(Some(&(fake.leave_out().unwrap(),).to_variant())),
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

fn engine(root: &StdPath, home: &str, drive: &StdPath, groves: SessionGroves) -> Engine {
    let config_dir = root.join(format!("{home}-config"));
    fs::create_dir_all(&config_dir).unwrap();
    fs::create_dir_all(root.join(home)).unwrap();
    Engine::new(
        Config {
            home: root.join(home),
            trash: root.join(format!("{home}-trash")),
            computer: Name::new("pc").unwrap(),
        },
        Box::new(Drive(Volume {
            id: VolumeId::new(7),
            label: Name::new("Backup").unwrap(),
            mount: Path::parse(&drive.to_string_lossy()).unwrap(),
            total: Size::new(1 << 40),
            free: Size::new(1 << 39),
            ejectable: true,
        })),
        Box::new(|_| None),
        Box::new(alder_config_gio::Store::at(
            config_dir,
            root.join("etc"),
            root.join("defaults"),
        )),
        Arc::new(groves),
    )
}

fn location() -> Location {
    Location {
        volume: VolumeId::new(7),
        folder: Path::root(),
    }
}

fn wait_for_end(e: &Engine) -> Status {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let s = e.status().unwrap();
        if !matches!(s, Status::Running(..)) {
            return s;
        }
        assert!(Instant::now() < until, "the run did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn put(root: &StdPath, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

#[test]
fn a_backup_lists_the_groves_and_a_restore_rebuilds_them_but_never_replaces_one() {
    let root = tempfile::tempdir().unwrap();
    let drive = root.path().join("drive");
    fs::create_dir_all(&drive).unwrap();
    fs::create_dir_all(root.path().join("fresh")).unwrap();

    // The old computer: two groves Groves made, a box it adopted (not a record), and the file
    // Groves keeps its definitions in.
    let old = Service::start(vec![
        def(1, "work", false),
        def(2, "play", false),
        def(3, "adopted-box", true),
    ]);
    let home = engine(root.path(), "home", &drive, old.asked_by());
    home.set_settings(Settings {
        location: Some(location()),
        when_connected: false,
        exclusions: Exclusions::defaults(),
    })
    .unwrap();
    put(&root.path().join("home"), "Documents/a.txt", b"alpha");
    put(&root.path().join("home"), DEFINITIONS, b"{}");
    home.back_up_now().unwrap();
    assert!(matches!(wait_for_end(&home), Status::Done { .. }));

    // The new account already has a grove called "work".
    let new = Service::start(vec![def(9, "work", false)]);
    let fresh = engine(root.path(), "fresh", &drive, new.asked_by());
    let found = fresh.find(&location()).unwrap();
    let preview = fresh.preview_restore(found[0].id).unwrap();
    assert_eq!(
        preview.rebuilt.iter().map(Name::as_str).collect::<Vec<_>>(),
        ["play"]
    );
    assert_eq!(
        preview
            .name_taken
            .iter()
            .map(Name::as_str)
            .collect::<Vec<_>>(),
        ["work"]
    );

    fresh.restore(found[0].id, None).unwrap();
    assert!(matches!(wait_for_end(&fresh), Status::Restored(_)));
    assert_eq!(new.names(), ["play", "work"], "play is back; work was kept");
    assert!(root.path().join("fresh/Documents/a.txt").exists());
    assert!(
        !root.path().join("fresh").join(DEFINITIONS).exists(),
        "the definitions file is Groves' to write, not a backup's"
    );
}

#[test]
fn backup_goes_on_without_groves_when_groves_cannot_be_asked() {
    let root = tempfile::tempdir().unwrap();
    let drive = root.path().join("drive");
    fs::create_dir_all(&drive).unwrap();
    let none = SessionGroves::with(|| Err(PortError::Unavailable("no bus".to_owned())));
    let home = engine(root.path(), "home", &drive, none);
    home.set_settings(Settings {
        location: Some(location()),
        when_connected: false,
        exclusions: Exclusions::defaults(),
    })
    .unwrap();
    put(&root.path().join("home"), "Documents/a.txt", b"alpha");
    home.back_up_now().unwrap();
    assert!(matches!(wait_for_end(&home), Status::Done { .. }));
}
