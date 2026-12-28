//! Groves answers on the bus with no window (#345), against real Podman and a session bus:
//!
//! ```text
//! dbus-run-session -- xvfb-run -a cargo test -p groves --test service -- --ignored
//! ```
//!
//! `groves --gapplication-service` is what D-Bus activation runs (`dev.alderlinux.Groves.service`).

use groves_backend::engine::{Engine, Paths};
use groves_client::GroveClient;
use groves_core::definition::{Definition, Options};
use groves_core::location::Roots;
use groves_core::port::{GroveRecords, GroveState, Groves, PortError};
use groves_kernel::{GroveId, GroveName, ImageRef};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

fn wait_until<T>(what: &str, secs: u64, mut f: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[test]
#[ignore = "needs rootless Podman, a session bus and a display (see the module comment)"]
fn the_service_answers_without_a_window_and_exits_when_idle() {
    let root = std::env::temp_dir().join(format!("groves-test-service-{}", std::process::id()));
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let paths = Paths {
        data_dir: root.join("data/groves"),
        host_data_dir: root.join("data/groves"),
        config_dir: root.join("config/groves"),
        home: home.clone(),
    };
    let engine = Engine::connect(paths, None).expect("connect");
    let name = format!("groves-test-svc-{}", std::process::id());
    let def = Definition {
        id: GroveId::parse("d22d22d22d22d22d22d22d22d22d22d2").unwrap(),
        name: GroveName::parse(&name).unwrap(),
        image: ImageRef::parse("docker.io/library/alpine:3.21").unwrap(),
        options: Options::default(),
        adopted: false,
    };
    engine
        .create(&def, &AtomicBool::new(false), &mut |_, _| {})
        .expect("create");

    let mut service = Command::new(env!("CARGO_BIN_EXE_groves"))
        .arg("--gapplication-service")
        .env("HOME", &home)
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .stdout(Stdio::null())
        .spawn()
        .expect("start groves");

    let result = std::panic::catch_unwind(|| {
        let roots = Roots {
            home: home.clone(),
            groves: home.join("Groves"),
        };
        let client = GroveClient::connect(roots).expect("the session bus");
        let grove = GroveName::parse(&name).unwrap();
        // The calls never start Groves, so this succeeds only once the service is on the bus
        // and has reached Podman.
        let listed = wait_until("the grove in the service's list", 60, || {
            client.list().ok()?.into_iter().find(|g| g.name == grove)
        });
        assert_ne!(listed.state, GroveState::Error);

        client.start(&grove).expect("Start");
        wait_until("the grove running", 60, || {
            let g = client.list().ok()?.into_iter().find(|g| g.name == grove)?;
            (g.state == GroveState::Running).then_some(())
        });
        client.stop(&grove).expect("Stop");
        wait_until("the grove stopped", 60, || {
            let g = client.list().ok()?.into_iter().find(|g| g.name == grove)?;
            (g.state == GroveState::Stopped).then_some(())
        });
    });

    // No window is open and no job runs: Groves exits by itself.
    let exited = result.is_ok().then(|| {
        wait_until("Groves to exit when idle", 90, || {
            service.try_wait().ok().flatten()
        })
    });
    let _ = service.kill();
    let _ = service.wait();
    let _ = engine.remove(&name);
    let _ = std::fs::remove_dir_all(&root);
    result.unwrap();
    assert!(exited.is_some_and(|s| s.success()), "{exited:?}");
}

/// Home backup's round trip on real Podman (#570): record the grove, delete it keeping its home,
/// rebuild it from the record, and find the file in its home as it was. Rebuilding again is
/// refused and changes nothing.
#[test]
#[ignore = "needs rootless Podman, a session bus and a display (see the module comment)"]
fn a_grove_is_rebuilt_from_its_record_over_its_home() {
    let root = std::env::temp_dir().join(format!("groves-test-rebuild-{}", std::process::id()));
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let paths = Paths {
        data_dir: root.join("data/groves"),
        host_data_dir: root.join("data/groves"),
        config_dir: root.join("config/groves"),
        home: home.clone(),
    };
    let engine = Engine::connect(paths.clone(), None).expect("connect");
    let name = format!("groves-test-rb-{}", std::process::id());
    let def = Definition {
        id: GroveId::parse("e33e33e33e33e33e33e33e33e33e33e3").unwrap(),
        name: GroveName::parse(&name).unwrap(),
        image: ImageRef::parse("docker.io/library/alpine:3.21").unwrap(),
        options: Options::default(),
        adopted: false,
    };
    groves_backend::engine::save_definitions(&paths, std::slice::from_ref(&def)).unwrap();
    engine
        .create(&def, &AtomicBool::new(false), &mut |_, _| {})
        .expect("create");
    let marker = paths.grove_home(&name).join("marker.txt");
    std::fs::create_dir_all(paths.grove_home(&name)).unwrap();
    std::fs::write(&marker, "as it was").unwrap();

    let spawn = || {
        Command::new(env!("CARGO_BIN_EXE_groves"))
            .arg("--gapplication-service")
            .env("HOME", &home)
            .env("XDG_DATA_HOME", root.join("data"))
            .env("XDG_CONFIG_HOME", root.join("config"))
            .stdout(Stdio::null())
            .spawn()
            .expect("start groves")
    };
    let roots = Roots {
        home: home.clone(),
        groves: home.join("Groves"),
    };
    let grove = GroveName::parse(&name).unwrap();
    let mut service = spawn();

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let client = GroveClient::connect(roots.clone()).expect("the session bus");
        let record = wait_until("the grove's record", 90, || {
            client
                .definitions()
                .ok()?
                .into_iter()
                .find(|r| r.name == name)
        });
        assert!(
            client
                .leave_out()
                .unwrap()
                .iter()
                .all(|p| !p.contains("Groves"))
        );
        // Rebuilding a grove that exists is refused.
        assert_eq!(
            client.rebuild(&record),
            Err(PortError::NameTaken(name.clone()))
        );

        // Delete the grove, keeping its home: the container goes and so does its definition.
        // A new Groves then starts on a machine without that grove.
        let _ = service.kill();
        let _ = service.wait();
        engine.remove(&name).unwrap();
        groves_backend::engine::save_definitions(&paths, &[]).unwrap();
        assert!(marker.exists(), "the home is kept");
        service = spawn();
        let client = GroveClient::connect(roots.clone()).expect("the session bus");
        wait_until("Groves to have reached Podman", 90, || {
            client.definitions().ok()
        })
        .iter()
        .for_each(|r| assert_ne!(r.name, name, "the grove is gone"));

        // Rebuild it from the record: running, with the file as it was.
        client.rebuild(&record).expect("Rebuild");
        wait_until("the rebuilt grove running", 240, || {
            let g = client.list().ok()?.into_iter().find(|g| g.name == grove)?;
            (g.state == GroveState::Running).then_some(())
        });
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), "as it was");
        let again = client.definitions().unwrap();
        assert_eq!(again.iter().filter(|r| r.name == name).count(), 1);
        assert_eq!(
            client.rebuild(&record),
            Err(PortError::NameTaken(name.clone()))
        );
    }));

    let _ = service.kill();
    let _ = service.wait();
    let _ = engine.remove(&name);
    let _ = std::fs::remove_dir_all(&root);
    result.unwrap();
}
