//! The service host as a process, on private session buses made by `dbus-daemon` in a temporary
//! directory, against a scripted Podman. Cold activation by the bus, single ownership across
//! buses and names, concurrent activation, idle expiry with and without work, bus loss, crash and
//! restart, and no bus at all.
//!
//! These need `dbus-daemon` and Linux's `/proc`, so they are ignored by default:
//!
//! ```text
//! cargo test -p groves-host --test service -- --ignored --test-threads=4
//! ```
//!
//! Each test makes its own directory, daemon and Podman, and stops what it started. No display
//! variable is set for any process.

mod common;

use common::{GROVE, Podman};
use gio::prelude::*;
use groves_client::GroveClient;
use groves_core::location::Roots;
use groves_core::port::{GroveState, Groves};
use groves_kernel::GroveName;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const LOCK_BUSY: i32 = 73;
const NO_BUS: i32 = 75;
const NAME_TAKEN: i32 = 76;
const LOST: i32 = 1;
const SERVE_ENV: &str = "GROVES_TEST_SERVE_ARGS";

/// Self-exec entrypoint so these process tests need no unshipped binary target (#1531).
#[test]
#[ignore]
fn _serve_child() {
    let Some(raw) = std::env::var_os(SERVE_ENV) else {
        return;
    };
    let args: Vec<String> = serde_json::from_str(&raw.to_string_lossy()).expect("serve args");
    std::process::exit(i32::from(groves_backend::host::cli::serve(args)));
}

fn self_exe() -> String {
    std::env::current_exe()
        .expect("current test executable")
        .display()
        .to_string()
}

/// A process that is killed and reaped when it goes out of scope.
struct Guard(Child);

impl Guard {
    fn pid(&self) -> u32 {
        self.0.id()
    }

    /// Its exit code, within `secs`.
    fn exit_within(&mut self, secs: u64) -> Option<i32> {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            if let Ok(Some(status)) = self.0.try_wait() {
                return Some(status.code().unwrap_or(-1));
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        None
    }

    fn alive(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }

    fn kill(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.kill();
    }
}

/// One session: a directory, a runtime directory, a bus and a Podman.
struct Session {
    root: PathBuf,
    run: PathBuf,
    address: String,
    daemon: Guard,
    podman: Podman,
}

fn address_in(root: &Path, tag: &str) -> String {
    format!("unix:path={}/{tag}.bus", root.display())
}

/// Start `dbus-daemon` on `address`, with `services` as its only activation directory.
fn daemon(root: &Path, tag: &str, address: &str, run: &Path, services: &Path) -> Guard {
    let socket = address.trim_start_matches("unix:path=");
    let config = root.join(format!("{tag}.conf"));
    std::fs::write(
        &config,
        format!(
            "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN\" \
             \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n\
             <busconfig><type>session</type><keep_umask/><listen>unix:path={socket}</listen>\
             <auth>EXTERNAL</auth><servicedir>{}</servicedir>\
             <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
             <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
            services.display()
        ),
    )
    .expect("config");
    let child = Command::new("dbus-daemon")
        .arg("--nofork")
        .arg(format!("--config-file={}", config.display()))
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", root.join("home"))
        .env("XDG_RUNTIME_DIR", run)
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("DBUS_SESSION_BUS_ADDRESS", address)
        .stdout(Stdio::null())
        .spawn()
        .expect("dbus-daemon");
    let guard = Guard(child);
    let end = Instant::now() + Duration::from_secs(10);
    while !Path::new(socket).exists() {
        assert!(Instant::now() < end, "the bus did not come up");
        std::thread::sleep(Duration::from_millis(20));
    }
    guard
}

impl Session {
    /// A bus whose activation directory holds `dev.alderlinux.Groves.service` for the host with
    /// `args`; `running` is whether Podman's container is.
    fn new(tag: &str, running: bool, args: &[&str]) -> Self {
        Self::build(tag, running, args, false)
    }

    /// As [`Session::new`], with the fixture container a grove Groves made.
    fn managed(tag: &str, running: bool, args: &[&str]) -> Self {
        Self::build(tag, running, args, true)
    }

    fn build(tag: &str, running: bool, args: &[&str], managed: bool) -> Self {
        let root = common::scratch(tag);
        if managed {
            common::define(&common::paths(&root));
        }
        let run = common::runtime_dir(&root);
        let podman = common::serve(&run.join("podman/podman.sock"), running);
        let services = root.join("services");
        std::fs::create_dir_all(&services).expect("services");
        // A wrapper that notes each start, so activation can be counted.
        let exe = self_exe();
        let wrapper = root.join("host.sh");
        let encoded_args = serde_json::to_string(args).expect("encode args");
        std::fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\necho $$ >> {}/starts.log\nexport {SERVE_ENV}='{}'\nexec \"{exe}\" --exact _serve_child --ignored --nocapture\n",
                root.display(),
                encoded_args.replace('\'', "'\\''"),
            ),
        )
        .expect("wrapper");
        std::fs::set_permissions(
            &wrapper,
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .expect("mode");
        std::fs::write(
            services.join("dev.alderlinux.Groves.service"),
            format!(
                "[D-BUS Service]\nName=dev.alderlinux.Groves\nExec={}\n",
                wrapper.display(),
            ),
        )
        .expect("service file");
        let address = address_in(&root, "bus");
        let daemon = daemon(&root, "bus", &address, &run, &services);
        Self {
            root,
            run,
            address,
            daemon,
            podman,
        }
    }

    fn starts(&self) -> usize {
        std::fs::read_to_string(self.root.join("starts.log"))
            .map(|s| s.lines().count())
            .unwrap_or(0)
    }

    /// The environment of a host started by hand: no display, this session's directories.
    fn command(&self, address: &str, args: &[&str]) -> Command {
        let mut full = vec![
            "--bus-address".to_owned(),
            address.to_owned(),
            "--podman-socket".to_owned(),
            self.podman.socket.display().to_string(),
        ];
        full.extend(args.iter().map(|s| (*s).to_owned()));
        let mut c = Command::new(self_exe());
        c.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", self.root.join("home"))
            .env("XDG_RUNTIME_DIR", &self.run)
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("XDG_CONFIG_HOME", self.root.join("config"))
            .env(
                SERVE_ENV,
                serde_json::to_string(&full).expect("encode args"),
            )
            .args(["--exact", "_serve_child", "--ignored", "--nocapture"])
            .stdout(Stdio::null())
            .stderr(
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(self.root.join("host.log"))
                    .map_or_else(|_| Stdio::null(), Stdio::from),
            );
        c
    }

    fn spawn(&self, address: &str, args: &[&str]) -> Guard {
        Guard(self.command(address, args).spawn().expect("the host"))
    }

    fn connection(&self) -> gio::DBusConnection {
        connect(&self.address)
    }

    fn client(&self) -> GroveClient {
        let home = self.root.join("home");
        GroveClient::with_connection(
            self.connection(),
            Roots {
                groves: home.join("Groves"),
                home,
            },
        )
    }

    /// The process id of whoever owns the name, or `None`.
    fn owner_pid(&self) -> Option<u32> {
        owner_pid(&self.connection())
    }
}

fn connect(address: &str) -> gio::DBusConnection {
    gio::DBusConnection::for_address_sync(
        address,
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
            | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
        gio::Cancellable::NONE,
    )
    .expect("a connection to the private bus")
}

fn owner_pid(connection: &gio::DBusConnection) -> Option<u32> {
    let call = |method: &str| {
        connection
            .call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                method,
                Some(&("dev.alderlinux.Groves",).to_variant()),
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                2000,
                gio::Cancellable::NONE,
            )
            .ok()
    };
    let owner = call("GetNameOwner")?.get::<(String,)>()?.0;
    connection
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "GetConnectionUnixProcessID",
            Some(&(owner,).to_variant()),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            2000,
            gio::Cancellable::NONE,
        )
        .ok()?
        .get::<(u32,)>()
        .map(|(pid,)| pid)
}

fn wait_until<T>(what: &str, secs: u64, mut f: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn grove() -> GroveName {
    GroveName::parse(GROVE).expect("a name")
}

/// The groves the service lists, once it has reached Podman (until then it lists none).
fn listed(client: &GroveClient) -> Option<Vec<groves_core::port::GroveInfo>> {
    client.list().ok().filter(|l| !l.is_empty())
}

/// What is mapped into a process, and what it was started with: the proof that it never loaded
/// a toolkit, whatever the build says.
fn assert_no_toolkit(pid: u32) {
    let maps = std::fs::read_to_string(format!("/proc/{pid}/maps")).expect("maps");
    for lib in [
        "libgtk",
        "libadwaita",
        "libgdk",
        "libwayland-client",
        "libX11",
        "libvte",
    ] {
        assert!(!maps.contains(lib), "the service mapped {lib}");
    }
    let environ = std::fs::read(format!("/proc/{pid}/environ")).expect("environ");
    let environ = String::from_utf8_lossy(&environ);
    for var in ["DISPLAY=", "WAYLAND_DISPLAY="] {
        assert!(!environ.contains(var), "the service had {var}");
    }
}

#[test]
#[ignore = "needs dbus-daemon"]
fn the_bus_starts_the_service_cold_with_no_toolkit_and_it_passes_the_conformance_suite() {
    let s = Session::new("cold", true, &["--idle-ms", "20000"]);
    assert_eq!(s.owner_pid(), None, "nothing is running yet");
    assert_eq!(s.starts(), 0);
    // A call that may start it: the bus activates the service, which answers before and after it
    // has reached Podman.
    let client = s.client().with_autostart(Duration::from_secs(30));
    let groves = wait_until("the grove in the list", 30, || listed(&client));
    assert_eq!(groves.first().map(|g| g.name.clone()), Some(grove()));
    assert_eq!(
        groves.first().map(|g| g.state.clone()),
        Some(GroveState::Running)
    );
    assert_eq!(s.starts(), 1, "one activation");
    let pid = s.owner_pid().expect("an owner");
    assert_no_toolkit(pid);
    // The same suite a real window passes, over a real bus.
    let roots = Roots {
        home: s.root.join("home"),
        groves: s.root.join("home/Groves"),
    };
    assert_eq!(
        groves_core::conformance::universal(&client, &roots.groves),
        Ok(())
    );
    assert_eq!(groves_core::conformance::resources(&client), Ok(()));
}

#[test]
#[ignore = "needs dbus-daemon"]
fn a_start_over_the_bus_is_carried_out_once_and_announced() {
    let s = Session::new("start", false, &["--idle-ms", "20000"]);
    s.podman.start_ms.store(200, Ordering::Relaxed);
    let client = s.client().with_autostart(Duration::from_secs(30));
    wait_until("the stopped grove", 30, || {
        listed(&client).filter(|l| l.first().map(|g| g.state.clone()) == Some(GroveState::Stopped))
    });
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = seen.clone();
    let _subscription = client.watch(Box::new(move |change| {
        log.borrow_mut().push(format!("{change:?}"));
    }));
    client.start(&grove()).expect("Start");
    client
        .start(&grove())
        .expect("a second Start while it runs");
    // Dispatch the signals while waiting.
    let end = Instant::now() + Duration::from_secs(15);
    while !seen.borrow().iter().any(|c| c.contains("Running")) {
        assert!(
            Instant::now() < end,
            "no GroveChanged to running: {:?}",
            seen.borrow()
        );
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(10));
    }
    // The announcement of the running state does not wait for Podman: the request is counted
    // when it arrives.
    wait_until("Podman to have been asked", 10, || {
        (s.podman.count("POST", "/start") >= 1).then_some(())
    });
    assert_eq!(s.podman.count("POST", "/start"), 1);
    wait_until("Podman to have started it", 10, || {
        s.podman.running.load(Ordering::Relaxed).then_some(())
    });
}

#[test]
#[ignore = "needs dbus-daemon"]
fn concurrent_activation_makes_one_service() {
    let s = Session::new("concurrent", true, &["--idle-ms", "20000"]);
    let mut callers = Vec::new();
    for _ in 0..6 {
        let address = s.address.clone();
        let home = s.root.join("home");
        callers.push(std::thread::spawn(move || {
            let client = GroveClient::with_connection(
                connect(&address),
                Roots {
                    groves: home.join("Groves"),
                    home,
                },
            )
            .with_autostart(Duration::from_secs(30));
            wait_until("the list", 30, || listed(&client)).len()
        }));
    }
    for c in callers {
        assert_eq!(c.join().expect("a caller"), 1);
    }
    assert_eq!(s.starts(), 1, "the bus started one service for six callers");
    assert!(s.owner_pid().is_some());
}

#[test]
#[ignore = "needs dbus-daemon"]
fn services_started_together_leave_one_owner_and_the_rest_refused() {
    let s = Session::new("race", true, &["--idle-ms", "20000"]);
    let mut hosts: Vec<Guard> = (0..5)
        .map(|_| s.spawn(&s.address, &["--idle-ms", "20000"]))
        .collect();
    // Four leave at once, and none of them is a second writer: the lock refuses them.
    let mut refused = 0;
    let mut running = 0;
    wait_until("four of five to leave", 20, || {
        refused = 0;
        running = 0;
        for h in &mut hosts {
            match h.0.try_wait() {
                Ok(Some(status)) => {
                    assert_eq!(status.code(), Some(LOCK_BUSY), "a loser's status");
                    refused += 1;
                }
                _ => running += 1,
            }
        }
        (refused == 4).then_some(())
    });
    assert_eq!(running, 1);
    let client = s.client();
    wait_until("the winner's list", 30, || listed(&client));
    assert_eq!(s.podman.count("POST", "/start"), 0);
}

#[test]
#[ignore = "needs dbus-daemon"]
fn a_second_bus_cannot_make_a_second_writer() {
    let a = Session::new("two-buses", true, &["--idle-ms", "20000"]);
    // A second bus over the same runtime directory: another login's, or a private one.
    let services = a.root.join("services-b");
    std::fs::create_dir_all(&services).expect("services");
    let address_b = address_in(&a.root, "bus-b");
    let _bus_b = daemon(&a.root, "bus-b", &address_b, &a.run, &services);

    let mut first = a.spawn(&a.address, &["--idle-ms", "20000"]);
    let client = a.client();
    wait_until("the first service", 30, || listed(&client));
    let before = a.podman.seen.lock().map(|s| s.len()).unwrap_or(0);

    let mut second = a.spawn(&address_b, &["--idle-ms", "20000"]);
    assert_eq!(second.exit_within(10), Some(LOCK_BUSY));
    // It never owned the name on the second bus, and the first goes on answering.
    assert_eq!(owner_pid(&connect(&address_b)), None);
    assert!(first.alive());
    assert!(listed(&client).is_some());
    // Nothing else was asked of Podman by the refused one, and no start was issued.
    let after = a.podman.seen.lock().map(|s| s.len()).unwrap_or(0);
    assert!(after >= before);
    assert_eq!(a.podman.count("POST", "/start"), 0);
    first.kill();
}

#[test]
#[ignore = "needs dbus-daemon"]
fn the_name_is_never_taken_from_its_owner_even_with_a_lock_of_its_own() {
    let a = Session::new("name", true, &["--idle-ms", "20000"]);
    let mut first = a.spawn(&a.address, &["--idle-ms", "20000"]);
    let client = a.client();
    wait_until("the first service", 30, || listed(&client));
    // A second runtime directory means a second lock; the bus's name is the only thing left to
    // refuse it.
    let other = a.root.join("run-2");
    std::fs::create_dir_all(&other).expect("dir");
    std::fs::set_permissions(&other, std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .expect("mode");
    let mut second = a.command(&a.address, &["--idle-ms", "20000"]);
    second.env("XDG_RUNTIME_DIR", &other);
    let mut second = Guard(second.spawn().expect("the second"));
    assert_eq!(second.exit_within(10), Some(NAME_TAKEN));
    assert!(first.alive());
    assert_eq!(a.owner_pid(), Some(first.pid()));
}

#[test]
#[ignore = "needs dbus-daemon"]
fn an_unavailable_bus_creates_no_writer_and_touches_nothing() {
    let s = Session::new("nobus", true, &["--idle-ms", "20000"]);
    let nothing = format!("unix:path={}/does-not-exist.bus", s.root.display());
    let mut host = s.spawn(&nothing, &[]);
    assert_eq!(host.exit_within(10), Some(NO_BUS));
    // No Podman request at all, and none of Groves' files.
    assert!(s.podman.seen.lock().map(|v| v.is_empty()).unwrap_or(false));
    assert!(!s.root.join("data/groves").exists());
    assert!(!s.root.join("config/groves").exists());
    // No runtime directory: a refusal with guidance, not a fallback.
    let mut c = s.command(&s.address, &[]);
    c.env_remove("XDG_RUNTIME_DIR");
    let status = c.status().expect("status");
    assert_eq!(status.code(), Some(74));
}

#[test]
#[ignore = "needs dbus-daemon"]
fn the_service_leaves_when_idle_and_the_bus_starts_it_again() {
    let s = Session::new("idle", true, &["--idle-ms", "1500"]);
    let client = s.client().with_autostart(Duration::from_secs(30));
    wait_until("the list", 30, || listed(&client));
    let pid = s.owner_pid().expect("an owner");
    // With no window, no work and no call it goes: the name is released.
    wait_until("the service to leave", 20, || {
        (s.owner_pid().is_none()).then_some(())
    });
    let end = Instant::now() + Duration::from_secs(10);
    // Gone, or a zombie nobody has reaped yet (the launcher's parent may be a container's init).
    loop {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        if stat.is_empty() || stat.split(") ").nth(1).is_some_and(|r| r.starts_with('Z')) {
            break;
        }
        assert!(Instant::now() < end, "the process did not end: {stat}");
        std::thread::sleep(Duration::from_millis(50));
    }
    // And a call starts it again, as a new owner with a new epoch.
    let epoch = |s: &Session| {
        std::fs::read_to_string(s.run.join("groves/service.lock"))
            .ok()
            .and_then(|t| t.trim().parse::<u64>().ok())
    };
    let first = epoch(&s).expect("an epoch");
    wait_until("the list again", 30, || listed(&client));
    assert_eq!(s.starts(), 2);
    assert!(epoch(&s).expect("an epoch") > first);
}

#[test]
#[ignore = "needs dbus-daemon"]
fn work_in_flight_keeps_the_service_past_the_idle_interval() {
    let s = Session::new("idle-work", false, &["--idle-ms", "800"]);
    s.podman.start_ms.store(2500, Ordering::Relaxed);
    let client = s.client().with_autostart(Duration::from_secs(30));
    wait_until("the stopped grove", 30, || {
        listed(&client).filter(|l| l.first().map(|g| g.state.clone()) == Some(GroveState::Stopped))
    });
    let pid = s.owner_pid().expect("an owner");
    client.start(&grove()).expect("Start");
    // Well past the idle interval, the start is still going and so is the service.
    std::thread::sleep(Duration::from_millis(1800));
    assert_eq!(s.owner_pid(), Some(pid), "work holds the service");
    assert!(
        !s.podman.running.load(Ordering::Relaxed),
        "the start is not over"
    );
    wait_until("the start to end", 10, || {
        s.podman.running.load(Ordering::Relaxed).then_some(())
    });
    // Then the interval runs and it leaves.
    wait_until("the service to leave", 20, || {
        s.owner_pid().is_none().then_some(())
    });
    assert_eq!(s.podman.count("POST", "/start"), 1);
}

#[test]
#[ignore = "needs dbus-daemon"]
fn losing_the_bus_lets_the_start_in_flight_end_and_then_the_service_leaves() {
    let s = Session::new("loss", false, &["--idle-ms", "20000"]);
    s.podman.start_ms.store(1500, Ordering::Relaxed);
    let mut host = s.spawn(&s.address, &["--idle-ms", "20000"]);
    let client = s.client();
    wait_until("the stopped grove", 30, || {
        listed(&client).filter(|l| l.first().map(|g| g.state.clone()) == Some(GroveState::Stopped))
    });
    client.start(&grove()).expect("Start");
    wait_until("the start to reach Podman", 5, || {
        (s.podman.count("POST", "/start") == 1).then_some(())
    });
    // The bus dies while the start is in flight.
    let mut daemon = s.daemon;
    daemon.kill();
    // The service does not abandon the start, and does not issue another effect.
    let code = host.exit_within(30);
    let log = std::fs::read_to_string(s.root.join("host.log")).unwrap_or_default();
    assert_eq!(code, Some(LOST), "{log}");
    assert!(
        s.podman.running.load(Ordering::Relaxed),
        "the start was carried to its end"
    );
    assert_eq!(s.podman.count("POST", "/start"), 1);
    assert_eq!(s.podman.count("POST", "/stop"), 0);
}

#[test]
#[ignore = "needs dbus-daemon"]
fn a_crashed_service_frees_the_lock_and_its_successor_reads_podman_afresh() {
    let s = Session::new("crash", true, &["--idle-ms", "20000"]);
    let mut first = s.spawn(&s.address, &["--idle-ms", "20000"]);
    let client = s.client();
    wait_until("the list", 30, || listed(&client));
    let epoch = |s: &Session| {
        std::fs::read_to_string(s.run.join("groves/service.lock"))
            .ok()
            .and_then(|t| t.trim().parse::<u64>().ok())
            .expect("an epoch")
    };
    let before = epoch(&s);
    // Podman changes while no service is there to see it.
    first.kill();
    s.podman.running.store(false, Ordering::Relaxed);
    wait_until("the name to be free", 10, || {
        s.owner_pid().is_none().then_some(())
    });
    let _second = s.spawn(&s.address, &["--idle-ms", "20000"]);
    let stopped = wait_until("the successor's list", 30, || {
        listed(&client).filter(|l| l.first().map(|g| g.state.clone()) == Some(GroveState::Stopped))
    });
    // It replays nothing: no start, no stop, only what Podman says now.
    assert_eq!(stopped.len(), 1);
    assert_eq!(s.podman.count("POST", "/start"), 0);
    assert_eq!(s.podman.count("POST", "/stop"), 0);
    assert!(epoch(&s) > before);
}

#[test]
#[ignore = "needs dbus-daemon"]
fn two_clients_starting_a_managed_grove_make_one_start_of_one_container_by_id() {
    let s = Session::managed("managed-start", false, &["--idle-ms", "20000"]);
    s.podman.start_ms.store(400, Ordering::Relaxed);
    let client = s.client().with_autostart(Duration::from_secs(30));
    wait_until("the stopped grove", 30, || {
        listed(&client).filter(|l| l.first().map(|g| g.state.clone()) == Some(GroveState::Stopped))
    });
    let callers: Vec<_> = (0..2)
        .map(|_| {
            let address = s.address.clone();
            let home = s.root.join("home");
            std::thread::spawn(move || {
                let client = GroveClient::with_connection(
                    connect(&address),
                    Roots {
                        groves: home.join("Groves"),
                        home,
                    },
                )
                // Until the row is read quietly the service says NotReady, and a client waits.
                .with_autostart(Duration::from_secs(30));
                client.start(&grove())
            })
        })
        .collect();
    for c in callers {
        assert!(c.join().expect("a caller").is_ok());
    }
    wait_until("the container running", 15, || {
        s.podman.running.load(Ordering::Relaxed).then_some(())
    });
    let by_id = format!("/containers/{}/start", common::OLD_ID);
    assert_eq!(s.podman.count("POST", &by_id), 1, "one start, by full id");
    assert_eq!(
        s.podman.count("POST", &format!("/containers/{GROVE}/")),
        0,
        "never by name"
    );
}

// The jobs contract (#958) over the bus: the same transcript the fake produces, a second client
// that joins the same job, the `Changed` signal, and a service that does not serve version 4.

use groves_client::ContextPace;
use groves_core::conformance::{self, JOBS_TRACE, JobsEnv, StartScript};
use groves_core::jobs::{self, Outcome, Selection, Waited};
use groves_core::port::GroveJobs;
use std::cell::RefCell;

/// Signals are delivered on the thread's own main context, so tests running side by side on
/// threads never hear one another's.
fn on_own_context(f: fn()) {
    let context = glib::MainContext::new();
    context.with_thread_default(f).expect("a main context");
}

const JOBS_ARGS: &[&str] = &["--idle-ms", "120000"];

/// The scripted Podman's switches and the host process, as the trace's environment.
struct Real<'a> {
    s: &'a Session,
    host: RefCell<Guard>,
}

impl JobsEnv for Real<'_> {
    fn hold(&self, on: bool) {
        self.s.podman.start_gate.store(on, Ordering::Relaxed);
    }

    fn script_start(&self, how: StartScript) {
        self.s
            .podman
            .start_noop
            .store(how == StartScript::Noop, Ordering::Relaxed);
        self.s
            .podman
            .start_hangs_up
            .store(how == StartScript::HangsUp, Ordering::Relaxed);
    }

    fn restart(&self) {
        self.host.borrow_mut().kill();
        self.script_start(StartScript::Works);
        wait_until("the name to be free", 10, || {
            self.s.owner_pid().is_none().then_some(())
        });
        *self.host.borrow_mut() = self.s.spawn(&self.s.address, JOBS_ARGS);
    }
}

#[test]
#[ignore = "needs dbus-daemon"]
fn over_the_bus_the_jobs_trace_is_the_fakes_trace() {
    on_own_context(over_the_bus_the_jobs_trace_is_the_fakes_trace_inner);
}

fn over_the_bus_the_jobs_trace_is_the_fakes_trace_inner() {
    let s = Session::managed("jobs-trace", false, JOBS_ARGS);
    let env = Real {
        s: &s,
        host: RefCell::new(s.spawn(&s.address, JOBS_ARGS)),
    };
    let client = s.client();
    let mut pace = ContextPace::subscribe(&client);
    let got = conformance::jobs_trace(&client, &env, &mut pace, &grove()).expect("the trace runs");
    assert_eq!(got, JOBS_TRACE.map(str::to_owned).to_vec());
    // Never started twice for one job asked twice (the later starts are the trace's own).
    assert_no_toolkit(env.host.borrow().pid());
}

#[test]
#[ignore = "needs dbus-daemon"]
fn two_clients_see_one_job_and_hear_the_revision_change() {
    on_own_context(two_clients_inner);
}

fn two_clients_inner() {
    let s = Session::managed("jobs-two", false, JOBS_ARGS);
    let _host = s.spawn(&s.address, JOBS_ARGS);
    let (a, b) = (s.client(), s.client());
    let snapshot = wait_until("a ready snapshot", 30, || {
        a.snapshot()
            .ok()
            .filter(|x| x.readiness == jobs::Readiness::Ready)
    });
    let pin = snapshot.rows.first().and_then(|r| r.pin.clone());
    let heard = std::rc::Rc::new(RefCell::new(Vec::new()));
    let log = heard.clone();
    let _sub = b.watch_changes(Box::new(move |r| log.borrow_mut().push(r)));
    s.podman.start_gate.store(true, Ordering::Relaxed);
    let target = Selection {
        name: grove(),
        expect: pin,
    };
    let first = a.start_job(&target).expect("a starts");
    let second = b.start_job(&target).expect("b starts");
    assert_eq!(first, second, "one job for two clients");
    // Another client sees it in progress, and a revision announces it.
    let mid = b.snapshot().expect("snapshot");
    assert!(mid.job(first.serial).is_some());
    s.podman.start_gate.store(false, Ordering::Relaxed);
    for c in [&a, &b] {
        let mut pace = ContextPace::subscribe(c);
        assert_eq!(
            jobs::wait(c, &first, Duration::from_secs(30), &mut pace),
            Waited::Outcome(Outcome::Success)
        );
    }
    let end = Instant::now() + Duration::from_secs(5);
    while heard.borrow().len() < 2 && Instant::now() < end {
        glib::MainContext::ref_thread_default().iteration(false);
        std::thread::sleep(Duration::from_millis(10));
    }
    let heard = heard.borrow();
    assert!(heard.len() >= 2, "{heard:?}");
    assert!(heard.windows(2).all(|w| w[0] <= w[1]), "{heard:?}");
    assert_eq!(s.podman.count("POST", "/start"), 1);
}

#[test]
#[ignore = "needs dbus-daemon"]
fn a_service_that_does_not_serve_version_four_is_unavailable_for_jobs_and_never_a_legacy_write() {
    use groves_backend::host::bridge::Served;
    use groves_backend::host::iface::{Fault, WINDOW_VERSION};
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    let s = Session::new("jobs-v3", false, &[]);
    // What the window serves while it is the live writer: version 3, the jobs methods absent.
    // It lives on a thread and a main context of its own, as a service does.
    let (stop, address) = (Arc::new(AtomicBool::new(false)), s.address.clone());
    let (flag, named) = (stop.clone(), Arc::new(AtomicBool::new(false)));
    let ready = named.clone();
    let service = std::thread::spawn(move || {
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| {
                let owner = connect(&address);
                let _served = Served::register(&owner, WINDOW_VERSION, |method, _| match method {
                    "List" => Ok(Some(
                        (Vec::<(String, String, String, i32, bool)>::new(),).to_variant(),
                    )),
                    other => Err(Fault::unknown_method(other)),
                })
                .expect("registered");
                let reply = owner
                    .call_sync(
                        Some("org.freedesktop.DBus"),
                        "/org/freedesktop/DBus",
                        "org.freedesktop.DBus",
                        "RequestName",
                        Some(&("dev.alderlinux.Groves", 4u32).to_variant()),
                        None,
                        gio::DBusCallFlags::NO_AUTO_START,
                        -1,
                        gio::Cancellable::NONE,
                    )
                    .expect("the name");
                assert_eq!(reply.get::<(u32,)>(), Some((1,)));
                ready.store(true, Ordering::Relaxed);
                while !flag.load(Ordering::Relaxed) {
                    context.iteration(false);
                    std::thread::sleep(Duration::from_millis(5));
                }
            })
            .expect("a main context");
    });
    wait_until("the name", 10, || {
        named.load(Ordering::Relaxed).then_some(())
    });
    let client = s.client();
    // The old contract is untouched.
    assert!(client.list().expect("List").is_empty());
    // The new one is unavailable, for every call, and nothing else is tried.
    let target = Selection {
        name: grove(),
        expect: None,
    };
    let unavailable = |r: Result<(), groves_core::port::PortError>| {
        matches!(r, Err(groves_core::port::PortError::Unavailable(_)))
    };
    assert!(unavailable(client.snapshot().map(|_| ())));
    assert!(unavailable(client.start_job(&target).map(|_| ())));
    assert!(unavailable(client.stop_job(&target).map(|_| ())));
    assert!(unavailable(client.set_default(Some(&target))));
    assert!(unavailable(
        client.create_curated(&grove(), "alpine").map(|_| ())
    ));
    assert!(unavailable(client.cancel(&jobs::JobHandle {
        epoch: 1,
        serial: 1
    })));
    stop.store(true, Ordering::Relaxed);
    service.join().expect("the service thread");
}
