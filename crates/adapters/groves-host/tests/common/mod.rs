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

pub struct Podman {
    pub socket: PathBuf,
    /// Every request, as `METHOD target`.
    pub seen: Arc<Mutex<Vec<String>>>,
    pub running: Arc<AtomicBool>,
    /// Drop every connection, as a Podman that is not there.
    pub down: Arc<AtomicBool>,
    /// How long a start takes, in milliseconds.
    pub start_ms: Arc<AtomicU64>,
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
    };
    let (seen, run, down, delay) = (
        podman.seen.clone(),
        podman.running.clone(),
        podman.down.clone(),
        podman.start_ms.clone(),
    );
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            if down.load(Ordering::Relaxed) {
                continue;
            }
            let (seen, run, delay) = (seen.clone(), run.clone(), delay.clone());
            std::thread::spawn(move || answer(stream, &seen, &run, &delay));
        }
    });
    podman
}

fn answer(
    mut stream: std::os::unix::net::UnixStream,
    seen: &Mutex<Vec<String>>,
    running: &AtomicBool,
    delay: &AtomicU64,
) {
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
    let (status, body) = if target.contains("/version") {
        (200, VERSION.to_owned())
    } else if target.contains("/info") {
        (200, INFO.to_owned())
    } else if target.contains("/containers/json") {
        let state = if up { "running" } else { "exited" };
        (
            200,
            LIST.replace("\"State\":\"running\"", &format!("\"State\":\"{state}\"")),
        )
    } else if target.contains("/images/json") {
        (200, IMAGES.to_owned())
    } else if target.contains(&format!("/containers/{GROVE}/json")) {
        let body = if up {
            INSPECT.to_owned()
        } else {
            INSPECT.replace(
                "\"Status\":\"running\",\"Running\":true",
                "\"Status\":\"exited\",\"Running\":false",
            )
        };
        (200, body)
    } else if method == "POST" && target.contains("/start") {
        std::thread::sleep(std::time::Duration::from_millis(
            delay.load(Ordering::Relaxed),
        ));
        running.store(true, Ordering::Relaxed);
        (204, String::new())
    } else if method == "POST" && target.contains("/stop") {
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
