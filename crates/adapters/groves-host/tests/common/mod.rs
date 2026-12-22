//! A scripted Podman on a Unix socket: one container, which starts and stops, and which can go
//! away (every connection is dropped) and come back.

#![allow(
    dead_code,
    reason = "shared by several test targets, each using some of it"
)]

use groves_engine::Paths;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const VERSION: &str = include_str!("../../../groves-podman/tests/fixtures/version.json");
const INFO: &str = include_str!("../../../groves-podman/tests/fixtures/info.json");
const LIST: &str = include_str!("../../../groves-podman/tests/fixtures/list.json");
const IMAGES: &str = include_str!("../../../groves-podman/tests/fixtures/images.json");
const INSPECT: &str = include_str!("../../../groves-podman/tests/fixtures/inspect.json");

/// The fixture container's name.
pub const GROVE: &str = "groves-fixture";
/// Its id, and the id of the container that replaces it.
pub const OLD_ID: &str = "c9399125cedeeadaffe5715ad3cf0af8bfc8ea8963950ea61529ab56ab35a3a0";
pub const NEW_ID: &str = "d9399125cedeeadaffe5715ad3cf0af8bfc8ea8963950ea61529ab56ab35a3a0";
/// The identity the fixture container's label carries.
pub const GROVE_ID: &str = "0123456789abcdef0123456789abcdef";

pub struct Podman {
    pub socket: PathBuf,
    /// Every request, as `METHOD target`.
    pub seen: Arc<Mutex<Vec<String>>>,
    pub running: Arc<AtomicBool>,
    /// Drop every connection, as a Podman that is not there.
    pub down: Arc<AtomicBool>,
    /// How long a start takes, in milliseconds.
    pub start_ms: Arc<AtomicU64>,
    /// The container was made again: another id under the same name.
    pub replaced: Arc<AtomicBool>,
    /// A start is answered, and nothing runs.
    pub start_noop: Arc<AtomicBool>,
    /// A start is not answered at all: the connection is closed.
    pub start_hangs_up: Arc<AtomicBool>,
    /// A start waits (up to twenty seconds) until this is cleared.
    pub start_gate: Arc<AtomicBool>,
    /// Podman has no containers at all.
    pub empty: Arc<AtomicBool>,
    /// An exec is answered: stdout `hello`, stderr `oops`, exit status 7. Off, Podman does not
    /// know the exec endpoints (the host's own update check then finds nothing).
    pub exec: Arc<AtomicBool>,
}

#[derive(Clone)]
struct Switches {
    running: Arc<AtomicBool>,
    delay: Arc<AtomicU64>,
    replaced: Arc<AtomicBool>,
    noop: Arc<AtomicBool>,
    hangs_up: Arc<AtomicBool>,
    gate: Arc<AtomicBool>,
    empty: Arc<AtomicBool>,
    exec: Arc<AtomicBool>,
}

impl Podman {
    pub fn count(&self, method: &str, what: &str) -> usize {
        self.seen
            .lock()
            .map(|s| {
                s.iter()
                    .filter(|l| l.starts_with(method) && l.contains(what))
                    .count()
            })
            .unwrap_or(0)
    }
}

/// Serve on `socket`, with the container running or not.
pub fn serve(socket: &Path, running: bool) -> Podman {
    std::fs::create_dir_all(socket.parent().expect("a parent")).expect("directory");
    std::fs::remove_file(socket).ok();
    let listener = UnixListener::bind(socket).expect("bind");
    let podman = Podman {
        socket: socket.to_path_buf(),
        seen: Arc::new(Mutex::new(Vec::new())),
        running: Arc::new(AtomicBool::new(running)),
        down: Arc::new(AtomicBool::new(false)),
        start_ms: Arc::new(AtomicU64::new(0)),
        replaced: Arc::new(AtomicBool::new(false)),
        start_noop: Arc::new(AtomicBool::new(false)),
        start_hangs_up: Arc::new(AtomicBool::new(false)),
        start_gate: Arc::new(AtomicBool::new(false)),
        empty: Arc::new(AtomicBool::new(false)),
        exec: Arc::new(AtomicBool::new(false)),
    };
    let switches = Switches {
        running: podman.running.clone(),
        delay: podman.start_ms.clone(),
        replaced: podman.replaced.clone(),
        noop: podman.start_noop.clone(),
        hangs_up: podman.start_hangs_up.clone(),
        gate: podman.start_gate.clone(),
        empty: podman.empty.clone(),
        exec: podman.exec.clone(),
    };
    let (seen, down) = (podman.seen.clone(), podman.down.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            if down.load(Ordering::Relaxed) {
                continue;
            }
            let (seen, switches) = (seen.clone(), switches.clone());
            std::thread::spawn(move || answer(stream, &seen, &switches));
        }
    });
    podman
}

fn answer(
    mut stream: std::os::unix::net::UnixStream,
    seen: &Mutex<Vec<String>>,
    switches: &Switches,
) {
    let (running, delay) = (&switches.running, &switches.delay);
    let Ok(clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(clone);
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let mut len = 0usize;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).is_err() || h.trim().is_empty() {
            break;
        }
        if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
            len = v.trim().parse().unwrap_or(0);
        }
    }
    if reader.read_exact(&mut vec![0u8; len]).is_err() {
        return;
    }
    let mut parts = first.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return;
    };
    if let Ok(mut s) = seen.lock() {
        s.push(format!("{method} {target}"));
    }
    let up = running.load(Ordering::Relaxed);
    let replaced = switches.replaced.load(Ordering::Relaxed);
    let (now_id, gone_id) = if replaced {
        (NEW_ID, OLD_ID)
    } else {
        (OLD_ID, NEW_ID)
    };
    let swap = |text: &str| text.replace(OLD_ID, now_id);
    let on_container = |suffix: &str| {
        target.contains(&format!("/containers/{GROVE}/{suffix}"))
            || target.contains(&format!("/containers/{now_id}/{suffix}"))
    };
    let (status, body) = if target.contains("/version") {
        (200, VERSION.to_owned())
    } else if target.contains("/info") {
        (200, INFO.to_owned())
    } else if target.contains("/containers/json") {
        let state = if up { "running" } else { "exited" };
        if switches.empty.load(Ordering::Relaxed) {
            (200, "[]".to_owned())
        } else {
            (
                200,
                swap(&LIST.replace("\"State\":\"running\"", &format!("\"State\":\"{state}\""))),
            )
        }
    } else if target.contains("/images/json") {
        (200, IMAGES.to_owned())
    } else if target.contains(&format!("/containers/{gone_id}/")) {
        (
            404,
            r#"{"cause":"no such container","message":"no such container","response":404}"#
                .to_owned(),
        )
    } else if on_container("json") {
        let body = if up {
            INSPECT.to_owned()
        } else {
            INSPECT.replace(
                "\"Status\":\"running\",\"Running\":true",
                "\"Status\":\"exited\",\"Running\":false",
            )
        };
        (200, swap(&body))
    } else if method == "POST" && on_container("start") {
        if switches.hangs_up.load(Ordering::Relaxed) {
            return;
        }
        let waiting = std::time::Instant::now();
        while switches.gate.load(Ordering::Relaxed)
            && waiting.elapsed() < std::time::Duration::from_secs(20)
        {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::thread::sleep(std::time::Duration::from_millis(
            delay.load(Ordering::Relaxed),
        ));
        if !switches.noop.load(Ordering::Relaxed) {
            running.store(true, Ordering::Relaxed);
        }
        (204, String::new())
    } else if switches.exec.load(Ordering::Relaxed) && method == "POST" && target.ends_with("/exec")
    {
        (201, r#"{"Id":"ex1"}"#.to_owned())
    } else if switches.exec.load(Ordering::Relaxed)
        && method == "POST"
        && target.contains("/exec/ex1/start")
    {
        let frame = |kind: u8, text: &str| {
            let mut f = vec![kind, 0, 0, 0];
            f.extend_from_slice(&u32::try_from(text.len()).unwrap_or(0).to_be_bytes());
            f.extend_from_slice(text.as_bytes());
            f
        };
        let mut body = frame(1, "hello\n");
        body.extend(frame(2, "oops\n"));
        let head = format!(
            "HTTP/1.1 200 X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).ok();
        stream.write_all(&body).ok();
        return;
    } else if switches.exec.load(Ordering::Relaxed) && target.contains("/exec/ex1/json") {
        (200, r#"{"ExitCode":7,"Running":false}"#.to_owned())
    } else if method == "POST" && on_container("stop") {
        running.store(false, Ordering::Relaxed);
        (204, String::new())
    } else {
        (
            404,
            r#"{"cause":"x","message":"not scripted","response":404}"#.to_owned(),
        )
    };
    write!(
        stream,
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .ok();
}

/// Groves' own directories under `root`, and Podman's default socket location for a runtime
/// directory under it.
pub fn paths(root: &Path) -> Paths {
    let home = root.join("home");
    std::fs::create_dir_all(&home).expect("home");
    Paths {
        data_dir: root.join("data/groves"),
        host_data_dir: root.join("data/groves"),
        config_dir: root.join("config/groves"),
        home,
    }
}

/// A runtime directory the way the session makes one: the user's own, closed to others.
pub fn runtime_dir(root: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = root.join("run");
    std::fs::create_dir_all(&dir).expect("runtime directory");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("mode");
    dir
}

/// A fresh directory for one test.
pub fn scratch(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("groves-host-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    std::fs::create_dir_all(&root).expect("scratch");
    root
}

/// Make the fixture container a grove Groves made: a definition with its identity, so the host
/// manages it instead of adopting it.
pub fn define(paths: &Paths) {
    use groves_core::definition::{Definition, Options};
    use groves_kernel::{GroveId, GroveName, ImageRef};
    let def = Definition {
        id: GroveId::parse(GROVE_ID).expect("id"),
        name: GroveName::parse(GROVE).expect("name"),
        image: ImageRef::parse("docker.io/library/alpine:3.21").expect("image"),
        options: Options::default(),
        adopted: false,
    };
    groves_engine::save_definitions(paths, &[def]).expect("definitions");
}
