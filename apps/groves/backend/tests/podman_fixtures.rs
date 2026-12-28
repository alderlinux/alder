//! The client against recorded Podman 5.7.0 replies, served by a fake
//! socket. Fixtures were recorded from a real rootless Podman and sanitised
//! (see tests/fixtures/README.md).

use groves_backend::podman::wire::PullProgress;
use groves_backend::podman::{Client, ExecSpec};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

struct Route {
    method: &'static str,
    needle: &'static str,
    status: u16,
    body: Vec<u8>,
    chunked: bool,
}

fn route(method: &'static str, needle: &'static str, body: Vec<u8>) -> Route {
    Route {
        method,
        needle,
        status: 200,
        body,
        chunked: false,
    }
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Serve routes; returns the socket path and the list of seen request bodies.
fn serve(routes: Vec<Route>) -> (PathBuf, Arc<Mutex<Vec<String>>>) {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!("groves-fake-{}-{n}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen2 = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let mut len = 0usize;
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                if h.trim().is_empty() {
                    break;
                }
                if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
            }
            let mut body = vec![0u8; len];
            reader.read_exact(&mut body).unwrap();
            let mut parts = first.split_whitespace();
            let (method, target) = (
                parts.next().unwrap().to_owned(),
                parts.next().unwrap().to_owned(),
            );
            seen2.lock().unwrap().push(format!(
                "{method} {target} {}",
                String::from_utf8_lossy(&body)
            ));
            let found = routes
                .iter()
                .find(|r| r.method == method && target.contains(r.needle));
            match found {
                None => {
                    let b = fixture("error-404.json");
                    write!(
                        stream,
                        "HTTP/1.1 404 Not Found\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        b.len()
                    )
                    .unwrap();
                    stream.write_all(&b).unwrap();
                }
                Some(r) if r.chunked => {
                    write!(
                        stream,
                        "HTTP/1.1 {} OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                        r.status
                    )
                    .unwrap();
                    for piece in r.body.chunks(37) {
                        write!(stream, "{:x}\r\n", piece.len()).unwrap();
                        stream.write_all(piece).unwrap();
                        stream.write_all(b"\r\n").unwrap();
                    }
                    stream.write_all(b"0\r\n\r\n").unwrap();
                }
                Some(r) => {
                    write!(
                        stream,
                        "HTTP/1.1 {} OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        r.status,
                        r.body.len()
                    )
                    .unwrap();
                    stream.write_all(&r.body).unwrap();
                }
            }
        }
    });
    (path, seen)
}

fn base() -> Vec<Route> {
    vec![route("GET", "/version", fixture("version.json"))]
}

#[test]
fn connect_reads_the_version() {
    let (sock, _) = serve(base());
    let c = Client::connect(&sock).unwrap();
    assert_eq!(c.version().version, "5.7.0");
}

#[test]
fn connect_refuses_old_podman() {
    let old = String::from_utf8(fixture("version.json"))
        .unwrap()
        .replace("\"Version\":\"5.7.0\"", "\"Version\":\"4.3.1\"");
    let (sock, _) = serve(vec![route("GET", "/version", old.into_bytes())]);
    let err = Client::connect(&sock).unwrap_err();
    assert!(err.to_string().contains("older"), "{err}");
}

#[test]
fn missing_socket_is_named() {
    let err = Client::connect(std::path::Path::new("/nonexistent/podman.sock")).unwrap_err();
    assert!(err.to_string().contains("podman.socket"));
}

#[test]
fn list_and_inspect() {
    let mut r = base();
    r.push(route("GET", "/containers/json", fixture("list.json")));
    r.push(route(
        "GET",
        "/containers/groves-fixture/json",
        fixture("inspect.json"),
    ));
    let (sock, seen) = serve(r);
    let c = Client::connect(&sock).unwrap();
    let list = c.list_containers("manager=distrobox").unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name(), "groves-fixture");
    assert!(list[0].is_running());
    assert_eq!(
        list[0].label("dev.alderlinux.groves.id"),
        Some("0123456789abcdef0123456789abcdef")
    );
    let i = c.inspect_container("groves-fixture").unwrap();
    assert_eq!(i.size_rw, Some(12541));
    assert_eq!(i.size_root_fs, Some(16_187_241));
    assert!(i.state.running);
    let seen = seen.lock().unwrap();
    assert!(
        seen.iter()
            .any(|s| s.contains("filters=%7B%22label%22%3A%5B%22manager%3Ddistrobox%22%5D%7D")),
        "{seen:?}"
    );
}

#[test]
fn not_found_is_typed() {
    let (sock, _) = serve(base());
    let c = Client::connect(&sock).unwrap();
    let e = c.inspect_container("nonexistent").unwrap_err();
    assert!(e.is_not_found());
    assert!(e.to_string().contains("no such container"));
}

#[test]
fn lifecycle_calls() {
    let mut r = base();
    r.push(route("POST", "/containers/create", fixture("create.json")));
    r.push(Route {
        method: "POST",
        needle: "/start",
        status: 204,
        body: vec![],
        chunked: false,
    });
    r.push(Route {
        method: "POST",
        needle: "/stop",
        status: 204,
        body: vec![],
        chunked: false,
    });
    r.push(Route {
        method: "DELETE",
        needle: "/containers/",
        status: 200,
        body: b"[{\"Id\":\"x\"}]".to_vec(),
        chunked: false,
    });
    let (sock, seen) = serve(r);
    let c = Client::connect(&sock).unwrap();
    let id = c.create_container(&sample_spec()).unwrap();
    assert_eq!(
        id,
        "c9399125cedeeadaffe5715ad3cf0af8bfc8ea8963950ea61529ab56ab35a3a0"
    );
    c.start_container("a").unwrap();
    c.stop_container("a", 5).unwrap();
    c.remove_container("a", true).unwrap();
    let seen = seen.lock().unwrap();
    assert!(
        seen.iter()
            .any(|s| s.starts_with("POST /v4.0.0/libpod/containers/create")
                && s.contains("\"nsmode\":\"keep-id\""))
    );
    assert!(
        seen.iter()
            .any(|s| s.starts_with("POST /v4.0.0/libpod/containers/a/stop?timeout=5"))
    );
    assert!(
        seen.iter()
            .any(|s| s.starts_with("DELETE /v4.0.0/libpod/containers/a?force=true&v=true"))
    );
}

fn sample_spec() -> groves_core::spec::ContainerSpec {
    sample_spec_for(groves_core::wire::KeepId::Sized)
}

fn sample_spec_for(keep_id: groves_core::wire::KeepId) -> groves_core::spec::ContainerSpec {
    use groves_core::definition::{Definition, Options};
    use groves_core::spec::{HostContext, container_spec};
    use groves_kernel::{GroveId, GroveName, ImageRef};
    let def = Definition {
        id: GroveId::parse("0123456789abcdef0123456789abcdef").unwrap(),
        name: GroveName::parse("groves-fixture").unwrap(),
        image: ImageRef::parse("docker.io/library/alpine:3.21").unwrap(),
        options: Options::default(),
        adopted: false,
    };
    let host = HostContext {
        user_name: "user".into(),
        uid: 1000,
        gid: 1000,
        home: "/home/user".into(),
        shell: "bash".into(),
        scripts_dir: "/scripts".into(),
        runtime_dir: None,
        root_dirs: None,
        net_files: vec![],
        var_home: None,
        crun: false,
        selinux_sys: false,
        keep_id,
    };
    container_spec(&def, &host)
}

/// Podman 4.9 rejects `keep-id:size=...` ("unknown option specified: size"), so the engine
/// asks the connected Podman's version and sends plain `keep-id` there (groves#16, closed).
#[test]
fn podman_4_9_gets_plain_keep_id() {
    use groves_core::wire::KeepId;
    let (sock, seen) = serve(vec![
        route("GET", "/version", fixture("version-4.9.json")),
        route("POST", "/containers/create", fixture("create.json")),
    ]);
    let c = Client::connect(&sock).unwrap();
    assert_eq!(c.version().version, "4.9.3");
    let keep_id = KeepId::for_podman_text(&c.version().version).unwrap();
    assert_eq!(keep_id, KeepId::Plain);
    c.create_container(&sample_spec_for(keep_id)).unwrap();
    let seen = seen.lock().unwrap();
    let body = seen
        .iter()
        .find(|s| s.starts_with("POST /v4.0.0/libpod/containers/create"))
        .expect("create request");
    assert!(body.contains("\"nsmode\":\"keep-id\""), "{body}");
    assert!(!body.contains("size"), "{body}");
}

#[test]
fn podman_5_7_keeps_the_sized_keep_id() {
    use groves_core::wire::KeepId;
    let (sock, seen) = serve(vec![
        route("GET", "/version", fixture("version.json")),
        route("POST", "/containers/create", fixture("create.json")),
    ]);
    let c = Client::connect(&sock).unwrap();
    let keep_id = KeepId::for_podman_text(&c.version().version).unwrap();
    assert_eq!(keep_id, KeepId::Sized);
    c.create_container(&sample_spec_for(keep_id)).unwrap();
    let seen = seen.lock().unwrap();
    assert!(seen.iter().any(|s| s.contains("\"value\":\"size=65536\"")));
}

#[test]
fn pull_reports_progress_over_a_chunked_stream() {
    let mut r = base();
    r.push(Route {
        method: "POST",
        needle: "/images/pull",
        status: 200,
        body: fixture("pull.ndjson"),
        chunked: true,
    });
    let (sock, _) = serve(r);
    let c = Client::connect(&sock).unwrap();
    let mut seen = Vec::new();
    let id = c
        .pull_image("docker.io/library/alpine:3.21", |p| {
            seen.push(p.clone());
            true
        })
        .unwrap();
    assert_eq!(
        id,
        "e50d940e9d2c4d81e5b3506b2ed87bfc7e91267b36ff016eb4b4cb21c39a3331"
    );
    assert!(
        seen.iter()
            .any(|p| matches!(p, PullProgress::Blob { short } if short == "871d48e9bf6b"))
    );
    assert!(matches!(seen.last(), Some(PullProgress::Done(_))));
}

#[test]
fn pull_error_inside_the_stream_is_an_error() {
    let mut r = base();
    r.push(Route {
        method: "POST",
        needle: "/images/pull",
        status: 200,
        body: b"{\"error\":\"manifest unknown\"}\n".to_vec(),
        chunked: true,
    });
    let (sock, _) = serve(r);
    let c = Client::connect(&sock).unwrap();
    let e = c.pull_image("nope", |_| true).unwrap_err();
    assert!(e.to_string().contains("manifest unknown"));
}

#[test]
fn events_stream_until_stopped() {
    let mut r = base();
    r.push(Route {
        method: "GET",
        needle: "/events",
        status: 200,
        body: fixture("events.ndjson"),
        chunked: true,
    });
    let (sock, _) = serve(r);
    let c = Client::connect(&sock).unwrap();
    let stop = AtomicBool::new(false);
    let mut actions = Vec::new();
    c.watch_events("manager=distrobox", &stop, |e| {
        actions.push(e.action.clone());
        true
    })
    .unwrap();
    assert_eq!(actions, ["died", "cleanup", "init", "start"]);
}

#[test]
fn stats_once_and_stream() {
    let mut r = base();
    r.push(Route {
        method: "GET",
        needle: "/containers/stats",
        status: 200,
        body: fixture("stats-stream.ndjson"),
        chunked: true,
    });
    let (sock, _) = serve(r);
    let c = Client::connect(&sock).unwrap();
    let stop = AtomicBool::new(false);
    let mut got = Vec::new();
    c.watch_stats(&["groves-fixture".into()], &stop, |s| {
        got.extend(s);
        true
    })
    .unwrap();
    assert_eq!(got[0].name, "groves-fixture");
    assert_eq!(got[0].mem_usage, 692_224);
}

#[test]
fn exec_demultiplexes_and_returns_the_exit_code() {
    let mut r = base();
    r.push(route(
        "POST",
        "/containers/groves-fixture/exec",
        fixture("exec-create.json"),
    ));
    // One stdout frame "hi\n" and one stderr frame "oops".
    let mut frames = vec![1, 0, 0, 0, 0, 0, 0, 3];
    frames.extend_from_slice(b"hi\n");
    frames.extend_from_slice(&[2, 0, 0, 0, 0, 0, 0, 4]);
    frames.extend_from_slice(b"oops");
    r.push(Route {
        method: "POST",
        needle: "/start",
        status: 200,
        body: frames,
        chunked: false,
    });
    r.push(route("GET", "/json", fixture("exec-inspect.json")));
    let (sock, _) = serve(r);
    let c = Client::connect(&sock).unwrap();
    let mut chunks = Vec::new();
    let out = c
        .exec(
            "groves-fixture",
            &ExecSpec::new(vec!["sh".into(), "-c".into(), "echo hi; exit 3".into()]),
            |o, b| chunks.push((o, b.to_vec())),
        )
        .unwrap();
    assert_eq!(out.stdout, b"hi\n");
    assert_eq!(out.stderr, b"oops");
    assert_eq!(out.exit_code, 3);
    assert_eq!(chunks.len(), 2);
}
