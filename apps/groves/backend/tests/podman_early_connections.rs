//! A socket-activated Podman can close the first connections before it answers (#678). The
//! client repeats what is safe to repeat, never repeats a create without looking for the
//! container first, and never repeats the rest.

use groves_backend::podman::{Client, Error};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

enum Reply {
    /// Close the connection after reading the request, answering nothing.
    Drop,
    Json(u16, &'static str),
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);
const VERSION: &str = include_str!("fixtures/version.json");

/// Serve `handler(method, target, n)`, where `n` counts the requests of that kind so far
/// (starting at 0); the version request is always answered. Returns the socket and the
/// log of `"METHOD target"` lines of every request seen, dropped or not.
fn serve(
    handler: impl Fn(&str, &str, usize) -> Reply + Send + 'static,
) -> (PathBuf, Arc<Mutex<Vec<String>>>) {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!("groves-early-{}-{n}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = seen.clone();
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
            let (method, target) = (parts.next().unwrap(), parts.next().unwrap());
            let line = format!("{method} {target}");
            let before = {
                let mut log = log.lock().unwrap();
                let before = log.iter().filter(|l| **l == line).count();
                log.push(line);
                before
            };
            let reply = if target.contains("/version") {
                Reply::Json(200, VERSION)
            } else {
                handler(method, target, before)
            };
            match reply {
                Reply::Drop => {}
                Reply::Json(status, text) => {
                    write!(
                        stream,
                        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                        text.len()
                    )
                    .unwrap();
                }
            }
        }
    });
    (path, seen)
}

fn connect(path: &std::path::Path) -> Client {
    Client::connect(path).expect("the version request is never dropped")
}

fn count(seen: &Arc<Mutex<Vec<String>>>, needle: &str) -> usize {
    seen.lock()
        .unwrap()
        .iter()
        .filter(|l| l.contains(needle))
        .count()
}

const INSPECT: &str = include_str!("fixtures/inspect.json");
const NOT_FOUND: &str = include_str!("fixtures/error-404.json");
const CREATED: &str = r#"{"Id":"abc123","Warnings":[]}"#;

#[test]
fn a_get_is_repeated_until_podman_answers() {
    let (sock, seen) = serve(|_, _, n| {
        if n < 2 {
            Reply::Drop
        } else {
            Reply::Json(200, "{}")
        }
    });
    let client = connect(&sock);
    client.host_info().unwrap();
    assert_eq!(count(&seen, "/info"), 3, "two dropped, the third answered");
}

#[test]
fn a_get_gives_up_after_four_attempts_with_the_typed_error() {
    let (sock, seen) = serve(|_, _, _| Reply::Drop);
    let client = connect(&sock);
    let err = client.host_info().unwrap_err();
    assert!(matches!(err, Error::NoResponse), "{err:?}");
    assert_eq!(count(&seen, "/info"), 4);
}

#[test]
fn an_answer_that_is_an_error_is_never_repeated() {
    let (sock, seen) = serve(|_, _, _| Reply::Json(500, r#"{"message":"boom"}"#));
    let client = connect(&sock);
    let err = client.host_info().unwrap_err();
    assert!(matches!(err, Error::Api { status: 500, .. }), "{err:?}");
    assert_eq!(count(&seen, "/info"), 1);
}

#[test]
fn start_and_stop_are_repeated() {
    let (sock, seen) = serve(|_, _, n| {
        if n < 1 {
            Reply::Drop
        } else {
            Reply::Json(204, "")
        }
    });
    let client = connect(&sock);
    client.start_container("g").unwrap();
    client.stop_container("g", 10).unwrap();
    assert_eq!(count(&seen, "/start"), 2);
    assert_eq!(count(&seen, "/stop"), 2);
}

#[test]
fn a_create_that_was_carried_out_is_not_made_twice() {
    // The first create is dropped, but the container exists afterwards (the service made it
    // and died before answering): the client finds it and returns its id; one create only.
    let (sock, seen) = serve(|m, target, _| match (m, target) {
        ("POST", t) if t.contains("/containers/create") => Reply::Drop,
        ("GET", t) if t.contains("/containers/groves-fixture/json") => Reply::Json(200, INSPECT),
        _ => Reply::Json(404, NOT_FOUND),
    });
    let client = connect(&sock);
    let spec = spec();
    let id = client.create_container(&spec).unwrap();
    assert!(!id.is_empty());
    assert_eq!(count(&seen, "POST /v"), 1, "{:?}", seen.lock().unwrap());
    assert_eq!(count(&seen, "/containers/groves-fixture/json"), 1);
}

#[test]
fn a_create_that_was_not_carried_out_is_sent_again_after_looking() {
    let (sock, seen) = serve(|m, target, n| match (m, target) {
        ("POST", t) if t.contains("/containers/create") => {
            if n == 0 {
                Reply::Drop
            } else {
                Reply::Json(201, CREATED)
            }
        }
        _ => Reply::Json(404, NOT_FOUND),
    });
    let client = connect(&sock);
    let id = client.create_container(&spec()).unwrap();
    assert_eq!(id, "abc123");
    assert_eq!(count(&seen, "POST /v"), 2);
    assert_eq!(
        count(&seen, "/containers/groves-fixture/json"),
        1,
        "it looked first"
    );
}

#[test]
fn a_create_never_goes_out_more_than_four_times() {
    let (sock, seen) = serve(|_, _, _| Reply::Drop);
    let client = connect(&sock);
    let err = client.create_container(&spec()).unwrap_err();
    // The first inspect is dropped too: its own (GET) repeats run out and say so.
    assert!(matches!(err, Error::NoResponse), "{err:?}");
    assert!(count(&seen, "POST /v") <= 4);
}

#[test]
fn other_posts_are_sent_once() {
    let (sock, seen) = serve(|_, _, _| Reply::Drop);
    let client = connect(&sock);
    let err = client.remove_container("g", true).unwrap_err();
    assert!(matches!(err, Error::NoResponse), "{err:?}");
    assert_eq!(count(&seen, "DELETE"), 1);
}

fn spec() -> groves_core::spec::ContainerSpec {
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
        keep_id: groves_core::wire::KeepId::Sized,
    };
    container_spec(&def, &host)
}
