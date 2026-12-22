//! `groves list`, `show`, `doctor` (#959), `enter`, `run` and `default` (#960) against the one
//! service. Here
//! the service is the one the bus starts when no display exists (`groves --gapplication-service`
//! with no `DISPLAY`), on a private `dbus-daemon`, against a scripted Podman: no display, no real
//! containers.
//!
//! They need `dbus-daemon`, so they are ignored by default:
//!
//! ```text
//! cargo test -p groves --test service_cli -- --ignored --test-threads=4
//! ```

#[path = "../../../../../crates/adapters/groves-host/tests/common/mod.rs"]
mod common;

use common::{Podman, GROVE, GROVE_ID, OLD_ID};
use groves_client::GroveClient;
use groves_core::location::Roots;
use groves_core::port::Groves;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_groves");

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

struct Session {
    root: PathBuf,
    run: PathBuf,
    address: String,
    podman: Option<Podman>,
    _daemon: Guard,
}

impl Session {
    /// A private bus whose activation directory holds a service file for `groves
    /// --gapplication-service` (when `with_service`), and a scripted Podman with the fixture
    /// container, which Groves made, running or not.
    fn new(tag: &str, running: bool, with_service: bool) -> Self {
        Self::build(tag, running, with_service, None)
    }

    /// As [`Session::new`], but the service the bus starts is the window's process: a hidden
    /// window on GTK's Broadway backend (`display` is Broadway's `:N`), with the host in it.
    fn windowed(tag: &str, running: bool, display: &str) -> Self {
        Self::build(tag, running, true, Some(display))
    }

    fn build(tag: &str, running: bool, with_service: bool, display: Option<&str>) -> Self {
        let root = common::scratch(tag);
        common::define(&common::paths(&root));
        let run = common::runtime_dir(&root);
        let podman = common::serve(&run.join("podman/podman.sock"), running);
        podman
            .exec
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let services = root.join("services");
        std::fs::create_dir_all(&services).expect("services");
        let wrapper = root.join("groves.sh");
        // The bus's environment is the service's: no display (or Broadway's), this session's
        // directories.
        let environment = match display {
            None => "unset DISPLAY WAYLAND_DISPLAY".to_owned(),
            Some(d) => format!(
                "unset WAYLAND_DISPLAY; export DISPLAY={d} GDK_BACKEND=broadway BROADWAY_DISPLAY={d}"
            ),
        };
        std::fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\n{environment}\necho $$ >> {}/starts.log\nexec {BIN} --gapplication-service\n",
                root.display()
            ),
        )
        .expect("wrapper");
        std::fs::set_permissions(
            &wrapper,
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .expect("mode");
        if with_service {
            std::fs::write(
                services.join("dev.alderlinux.Groves.service"),
                format!(
                    "[D-BUS Service]\nName=dev.alderlinux.Groves\nExec={}\n",
                    wrapper.display()
                ),
            )
            .expect("service file");
        }
        let address = format!("unix:path={}/bus.sock", root.display());
        let socket = address.trim_start_matches("unix:path=").to_owned();
        let config = root.join("bus.conf");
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
            .env("XDG_RUNTIME_DIR", &run)
            .env("XDG_DATA_HOME", root.join("data"))
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("DBUS_SESSION_BUS_ADDRESS", &address)
            .stdout(Stdio::null())
            .spawn()
            .expect("dbus-daemon");
        let daemon = Guard(child);
        let end = Instant::now() + Duration::from_secs(10);
        while !Path::new(&socket).exists() {
            assert!(Instant::now() < end, "the bus did not come up");
            std::thread::sleep(Duration::from_millis(20));
        }
        Self {
            root,
            run,
            address,
            podman: Some(podman),
            _daemon: daemon,
        }
    }

    fn podman(&self) -> &Podman {
        self.podman.as_ref().expect("podman")
    }

    /// `groves ARGS` as a user of this session: no display.
    fn groves(&self, args: &[&str]) -> Output {
        Command::new(BIN)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", self.root.join("home"))
            .env("XDG_RUNTIME_DIR", &self.run)
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("XDG_CONFIG_HOME", self.root.join("config"))
            .env("DBUS_SESSION_BUS_ADDRESS", &self.address)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .expect("groves")
    }

    fn client(&self) -> GroveClient {
        let conn = gio::DBusConnection::for_address_sync(
            &self.address,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
            None,
            gio::Cancellable::NONE,
        )
        .expect("a connection to the private bus");
        let home = self.root.join("home");
        GroveClient::with_connection(
            conn,
            Roots {
                groves: home.join("Groves"),
                home,
            },
        )
    }

    fn starts(&self) -> usize {
        std::fs::read_to_string(self.root.join("starts.log"))
            .map(|s| s.lines().count())
            .unwrap_or(0)
    }

    fn default_file(&self) -> Option<String> {
        std::fs::read_to_string(self.root.join("config/groves/default-grove")).ok()
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
#[ignore = "needs dbus-daemon"]
fn with_no_service_every_command_is_unavailable_and_writes_nothing() {
    let s = Session::new("cli-none", false, false);
    for args in [
        vec!["run", GROVE, "--", "true"],
        vec!["enter", GROVE],
        vec!["default", "set", GROVE],
        vec!["default", "clear"],
    ] {
        let began = Instant::now();
        let out = s.groves(&args);
        assert_eq!(
            out.status.code(),
            Some(4),
            "{args:?}: {}",
            text(&out.stderr)
        );
        assert!(began.elapsed() < Duration::from_secs(20), "{args:?} waited");
        assert!(text(&out.stdout).is_empty(), "nothing on stdout");
    }
    // Nothing was started and nothing was written: no second writer, no fallback to the engine.
    assert_eq!(s.podman().count("POST", "/start"), 0);
    assert_eq!(s.podman().count("POST", "/exec"), 0);
    assert!(s.default_file().is_none());
}

#[test]
#[ignore = "needs dbus-daemon"]
fn run_waits_for_the_one_start_then_execs_by_id_with_streams_and_status_kept() {
    let s = Session::new("cli-run", false, true);
    let out = s.groves(&[
        "run",
        GROVE,
        "--",
        "sh",
        "-c",
        "echo hello; echo oops >&2; exit 7",
    ]);
    // The scripted exec says: stdout "hello", stderr "oops", exit status 7.
    assert_eq!(out.status.code(), Some(7), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "hello\n");
    assert_eq!(
        text(&out.stderr),
        "oops\n",
        "progress never mixes into the streams"
    );
    // One start, by id; the exec the command makes is in that container, by its id.
    assert_eq!(
        s.podman()
            .count("POST", &format!("/containers/{OLD_ID}/start")),
        1
    );
    assert_eq!(
        s.podman()
            .count("POST", &format!("/containers/{GROVE}/start")),
        0
    );
    // The command's own exec is in that container, by its id (the service's update check may
    // look in the same container too).
    assert!(
        s.podman()
            .count("POST", &format!("/containers/{OLD_ID}/exec"))
            >= 1
    );
    assert_eq!(s.starts(), 1, "the bus started one service");

    // A second command finds the grove running and the same service: no second start.
    let out = s.groves(&["run", GROVE, "--", "true"]);
    assert_eq!(out.status.code(), Some(7));
    assert_eq!(
        s.podman()
            .count("POST", &format!("/containers/{OLD_ID}/start")),
        1
    );
    assert_eq!(s.starts(), 1);
}

#[test]
#[ignore = "needs dbus-daemon"]
fn ga1_two_commands_at_once_make_one_start() {
    let s = Session::new("cli-two", false, true);
    s.podman()
        .start_ms
        .store(1500, std::sync::atomic::Ordering::Relaxed);
    let a = std::thread::scope(|scope| {
        let first = scope.spawn(|| s.groves(&["run", GROVE, "--", "true"]));
        let second = scope.spawn(|| s.groves(&["run", GROVE, "--", "true"]));
        (first.join().expect("a"), second.join().expect("b"))
    });
    assert_eq!(a.0.status.code(), Some(7), "{}", text(&a.0.stderr));
    assert_eq!(a.1.status.code(), Some(7), "{}", text(&a.1.stderr));
    assert_eq!(
        s.podman()
            .count("POST", &format!("/containers/{OLD_ID}/start")),
        1,
        "a racing start and entry are one"
    );
    assert_eq!(s.starts(), 1);
}

#[test]
#[ignore = "needs dbus-daemon"]
fn ga3_a_replaced_grove_is_refused_for_the_earlier_selection_and_nothing_starts() {
    let s = Session::new("cli-refuse", false, true);
    // The container was made again under the same name before the service first read Podman, and
    // the grove was selected, earlier, as OLD_ID.
    s.podman()
        .replaced
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let expect = format!("{GROVE_ID}:{OLD_ID}");
    let out = s.groves(&["run", GROVE, "--expect", &expect, "--", "true"]);
    assert_eq!(out.status.code(), Some(5), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("replaced"));
    let out = s.groves(&["enter", GROVE, "--expect", &expect]);
    assert_eq!(out.status.code(), Some(5), "{}", text(&out.stderr));
    // A malformed expectation is a usage error.
    let out = s.groves(&["run", GROVE, "--expect", "nonsense", "--", "true"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    // An unknown name is not found; no other grove is entered in its place.
    let out = s.groves(&["run", "nowhere", "--", "true"]);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("no grove called nowhere"));
    // Neither the old nor the new container was started or entered.
    assert_eq!(s.podman().count("POST", "/start"), 0);
    assert_eq!(s.podman().count("POST", "/exec"), 0);
}

#[test]
#[ignore = "needs dbus-daemon"]
fn default_set_goes_through_the_running_service_and_the_next_list_reports_it() {
    let s = Session::new("cli-default", true, true);
    let client = s.client().with_autostart(Duration::from_secs(30));
    let name = groves_kernel::GroveName::parse(GROVE).expect("name");
    // Bring the service up and let it read Podman.
    let end = Instant::now() + Duration::from_secs(30);
    let first = loop {
        let listed = client
            .list()
            .ok()
            .and_then(|l| l.into_iter().find(|g| g.name == name));
        if let Some(g) = listed {
            break g;
        }
        assert!(Instant::now() < end, "no list");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(!first.is_default);

    // #1213: the service is running; the command tells it, and its next List says so.
    let out = s.groves(&["default", "set", GROVE]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).is_empty() && text(&out.stderr).is_empty(),
        "silent on commit"
    );
    let listed = client
        .list()
        .expect("list")
        .into_iter()
        .find(|g| g.name == name)
        .expect("row");
    assert!(
        listed.is_default,
        "the running service reports the new default"
    );
    assert_eq!(s.default_file().as_deref().map(str::trim), Some(GROVE_ID));
    // Legacy offline read: no bus, no Podman.
    let out = s.groves(&["default"]);
    assert_eq!(text(&out.stdout), format!("{GROVE}\n"));
    assert_eq!(s.starts(), 1, "one service the whole time");

    // An unknown name changes nothing.
    let out = s.groves(&["default", "set", "nowhere"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("no grove called nowhere"));
    assert_eq!(s.default_file().as_deref().map(str::trim), Some(GROVE_ID));

    let out = s.groves(&["default", "clear"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let listed = client
        .list()
        .expect("list")
        .into_iter()
        .find(|g| g.name == name)
        .expect("row");
    assert!(!listed.is_default);
    assert_eq!(s.groves(&["default"]).status.code(), Some(1));
    // Usage.
    assert_eq!(s.groves(&["default", "set"]).status.code(), Some(2));
}

/// A process that is killed and reaped when it goes out of scope.
fn broadway(display: &str, run: &Path) -> Guard {
    let child = Command::new("gtk4-broadwayd")
        .env("XDG_RUNTIME_DIR", run)
        .arg(display)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("gtk4-broadwayd");
    std::thread::sleep(Duration::from_millis(500));
    Guard(child)
}

#[test]
#[ignore = "needs dbus-daemon and gtk4-broadwayd"]
fn the_window_process_is_the_service_and_the_one_writer() {
    let display = format!(":{}", 40 + std::process::id() % 50);
    let s = Session::windowed("cli-window", false, &display);
    let _broadway = broadway(&display, &s.run);
    let client = s.client().with_autostart(Duration::from_secs(60));
    let name = groves_kernel::GroveName::parse(GROVE).expect("name");

    // The window's process answers version 4: the command line works against it, and the start is
    // the host's (by container id), once.
    let out = s.groves(&["run", GROVE, "--", "true"]);
    assert_eq!(out.status.code(), Some(7), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "hello\n");
    assert_eq!(
        s.podman()
            .count("POST", &format!("/containers/{OLD_ID}/start")),
        1
    );
    assert_eq!(
        s.podman()
            .count("POST", &format!("/containers/{GROVE}/start")),
        0
    );
    assert_eq!(s.starts(), 1);

    // The default is committed by that process, and its next List says so (#1213).
    let out = s.groves(&["default", "set", GROVE]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let row = client
        .list()
        .expect("list")
        .into_iter()
        .find(|g| g.name == name)
        .expect("row");
    assert!(row.is_default);

    // A card's Start is the host's too: stop it, then ask for a terminal, which starts a stopped
    // grove first (the window's own path), and the start is one more POST by id.
    client.stop(&name).expect("Stop");
    let end = Instant::now() + Duration::from_secs(20);
    while client
        .list()
        .ok()
        .and_then(|l| l.into_iter().find(|g| g.name == name))
        .is_some_and(|g| g.state != groves_core::port::GroveState::Stopped)
    {
        assert!(
            Instant::now() < end,
            "the service did not see the grove stop"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    let before = s
        .podman()
        .count("POST", &format!("/containers/{OLD_ID}/start"));
    // The window has to have read the stop itself; ask until it has.
    let end = Instant::now() + Duration::from_secs(30);
    while s
        .podman()
        .count("POST", &format!("/containers/{OLD_ID}/start"))
        == before
    {
        assert!(
            Instant::now() < end,
            "OpenTerminal did not start the stopped grove"
        );
        client.open_terminal(&name).ok();
        std::thread::sleep(Duration::from_millis(500));
    }
    assert_eq!(
        s.podman()
            .count("POST", &format!("/containers/{GROVE}/start")),
        0
    );

    // Another service on this runtime directory cannot be a second writer: the lock is held.
    let second = Command::new(BIN)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", s.root.join("home"))
        .env("XDG_RUNTIME_DIR", &s.run)
        .env("XDG_DATA_HOME", s.root.join("data"))
        .env("XDG_CONFIG_HOME", s.root.join("config"))
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            format!("unix:path={}/other.sock", s.root.display()),
        )
        .arg("--gapplication-service")
        .output()
        .expect("second service");
    assert!(
        matches!(second.status.code(), Some(73 | 75)),
        "no second writer: {:?} {}",
        second.status.code(),
        text(&second.stderr)
    );
}

fn scripts_installed(s: &Session) -> bool {
    s.root.join("data/groves/distrobox").exists()
}

fn json(out: &Output) -> serde_json::Value {
    let text = text(&out.stdout);
    assert_eq!(text.lines().count(), 1, "one line of JSON: {text:?}");
    serde_json::from_str(&text).expect("JSON")
}

#[test]
#[ignore = "needs dbus-daemon"]
fn list_and_show_start_the_service_and_change_nothing() {
    // Running, so a service that checked for updates would exec in it.
    let s = Session::new("cli-list", true, true);
    let out = s.groves(&["list"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        format!(
            "NAME            KIND      STATE          DEFAULT\n{GROVE}  managed   running        -\n"
        )
    );
    assert!(text(&out.stderr).is_empty());
    assert_eq!(s.starts(), 1, "cold activation");

    let row = serde_json::json!({
        "name": GROVE, "kind": "managed", "state": "running", "default": false
    });
    let out = s.groves(&["--json", "list"]);
    assert_eq!(
        json(&out),
        serde_json::json!({"version": 1, "command": "list", "result": [row], "error": null})
    );
    let out = s.groves(&["--json", "show", GROVE]);
    assert_eq!(
        json(&out),
        serde_json::json!({"version": 1, "command": "show", "result": row, "error": null})
    );
    let out = s.groves(&["show", GROVE]);
    assert_eq!(
        text(&out.stdout),
        format!("name     {GROVE}\nkind     managed\nstate    running\ndefault  -\n")
    );

    let out = s.groves(&["--json", "show", "nowhere"]);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(
        json(&out),
        serde_json::json!({"version": 1, "command": "show", "result": null,
            "error": {"code": "not-found", "step": "select"}})
    );
    assert!(text(&out.stderr).contains("no grove called nowhere"));

    // Nothing was started, stopped, run or installed by reading. An update check would follow
    // the service's first reading on its own thread: give it time to show.
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(s.podman().count("POST", ""), 0);
    assert!(!scripts_installed(&s));
    assert!(s.default_file().is_none());

    // A reader that goes away is not a failure.
    let mut child = Command::new(BIN)
        .env_clear()
        .env("HOME", s.root.join("home"))
        .env("XDG_RUNTIME_DIR", &s.run)
        .env("XDG_DATA_HOME", s.root.join("data"))
        .env("XDG_CONFIG_HOME", s.root.join("config"))
        .env("DBUS_SESSION_BUS_ADDRESS", &s.address)
        .arg("list")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("groves");
    drop(child.stdout.take());
    let out = child.wait_with_output().expect("groves");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(!text(&out.stderr).contains("panic"));
}

#[test]
#[ignore = "needs dbus-daemon"]
fn an_empty_list_a_broken_store_and_no_podman_are_told_apart() {
    let s = Session::new("cli-empty", false, true);
    s.podman()
        .empty
        .store(true, std::sync::atomic::Ordering::Relaxed);
    std::fs::remove_file(s.root.join("config/groves/groves.json")).expect("definitions");
    let out = s.groves(&["list"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stdout).is_empty());
    assert!(text(&out.stderr).contains("No groves yet"));
    let out = s.groves(&["--json", "list"]);
    assert_eq!(json(&out)["result"], serde_json::json!([]));

    let s = Session::new("cli-store", false, true);
    std::fs::write(
        s.root.join("config/groves/groves.json"),
        "{\"secret-token\": nonsense",
    )
    .expect("write");
    let out = s.groves(&["--json", "list"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert_eq!(json(&out)["error"]["code"], "store");
    assert!(!text(&out.stderr).contains("secret-token"), "redacted");
    let out = s.groves(&["doctor"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
    assert!(text(&out.stdout).contains("unreadable"));
    assert!(!text(&out.stdout).contains("secret-token"), "redacted");

    let mut s = Session::new("cli-nopodman", false, true);
    s.podman = None;
    std::fs::remove_file(s.run.join("podman/podman.sock")).expect("socket");
    let out = s.groves(&["--json", "list"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert_eq!(
        json(&out)["error"],
        serde_json::json!({"code": "engine", "step": "engine"})
    );
}

#[test]
#[ignore = "needs dbus-daemon"]
fn doctor_reports_each_part_and_starts_nothing() {
    let s = Session::new("cli-doctor", true, true);
    let out = s.groves(&["--json", "doctor"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let parts = json(&out)["result"]["components"].clone();
    for part in ["bus", "service", "store", "engine"] {
        assert_eq!(parts[part]["status"], "ok", "{part}: {parts}");
    }
    assert_eq!(parts["store"]["detail"], "1 grove");
    assert_eq!(s.starts(), 0, "doctor never starts the service");
    assert_eq!(s.podman().count("POST", ""), 0);
    assert!(!scripts_installed(&s));

    // Running, it is asked for its readiness.
    assert_eq!(s.groves(&["list"]).status.code(), Some(0));
    let out = s.groves(&["doctor"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("running, interface 4"),
        "{}",
        text(&out.stdout)
    );

    let s = Session::new("cli-doctor-off", false, false);
    std::fs::remove_file(s.run.join("podman/podman.sock")).expect("socket");
    let out = s.groves(&["--json", "doctor"]);
    assert_eq!(out.status.code(), Some(4), "{}", text(&out.stderr));
    let parts = json(&out)["result"]["components"].clone();
    assert_eq!(parts["service"]["status"], "missing");
    assert_ne!(parts["engine"]["status"], "ok");
    assert!(
        !s.run.join("podman/podman.sock").exists(),
        "no socket is enabled"
    );
}

#[test]
#[ignore = "needs dbus-daemon"]
fn without_a_service_or_a_bus_reads_are_unavailable() {
    let s = Session::new("cli-noread", false, false);
    let out = s.groves(&["--json", "list"]);
    assert_eq!(out.status.code(), Some(4), "{}", text(&out.stderr));
    assert_eq!(
        json(&out)["error"],
        serde_json::json!({"code": "unavailable", "step": "service"})
    );

    // No bus at all: none is started.
    let out = Command::new(BIN)
        .env_clear()
        .env("HOME", s.root.join("home"))
        .env("XDG_RUNTIME_DIR", s.root.join("empty-run"))
        .env("DISPLAY", ":99")
        .args(["--json", "list"])
        .output()
        .expect("groves");
    assert_eq!(out.status.code(), Some(4), "{}", text(&out.stderr));
    assert_eq!(json(&out)["error"]["step"], "bus");
}

#[test]
#[ignore = "needs dbus-daemon and gtk4-broadwayd"]
fn reading_from_the_hidden_window_process_changes_nothing_either() {
    let display = format!(":{}", 100 + std::process::id() % 50);
    let s = Session::windowed("cli-window-list", true, &display);
    let _broadway = broadway(&display, &s.run);
    let out = s.groves(&["list"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains(GROVE));
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(s.podman().count("POST", ""), 0);
    assert!(!scripts_installed(&s));
}
