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

#[test]
fn images_fixture_distinguishes_missing_null_zero_and_positive_size() {
    // Recorded Podman 5.7.0 fixture has a positive Size.
    let recorded = String::from_utf8(fixture("images.json")).unwrap();
    let mut r = base();
    r.push(route("GET", "/images/json", recorded.clone().into_bytes()));
    let (sock, _) = serve(r);
    let c = Client::connect(&sock).unwrap();
    let imgs = c.list_images().unwrap();
    assert_eq!(imgs.len(), 1);
    assert_eq!(imgs[0].size, Some(16_174_700));
    assert_eq!(
        groves_backend::engine::image_sizes_of(&imgs),
        vec![(imgs[0].id.clone(), 16_174_700)]
    );

    // Build compatible fixture entries covering omitted Size, explicit null, explicit 0, positive.
    let mut entry: serde_json::Value =
        serde_json::from_str::<Vec<serde_json::Value>>(&recorded).unwrap()[0].clone();
    let mut omitted = entry.clone();
    omitted["Id"] = serde_json::json!("img-omitted");
    omitted.as_object_mut().unwrap().remove("Size");

    let mut null_size = entry.clone();
    null_size["Id"] = serde_json::json!("img-null");
    null_size["Size"] = serde_json::Value::Null;

    let mut zero_size = entry.clone();
    zero_size["Id"] = serde_json::json!("img-zero");
    zero_size["Size"] = serde_json::json!(0);

    entry["Id"] = serde_json::json!("img-pos");
    entry["Size"] = serde_json::json!(2048);

    let body = serde_json::to_vec(&vec![omitted, null_size, zero_size, entry]).unwrap();
    let mut r = base();
    r.push(route("GET", "/images/json", body));
    let (sock, _) = serve(r);
    let c = Client::connect(&sock).unwrap();
    let imgs = c.list_images().unwrap();
    assert_eq!(imgs[0].size, None);
    assert_eq!(imgs[1].size, None);
    assert_eq!(imgs[2].size, Some(0));
    assert_eq!(imgs[3].size, Some(2048));
    assert_eq!(
        groves_backend::engine::image_sizes_of(&imgs),
        vec![("img-zero".into(), 0), ("img-pos".into(), 2048)]
    );
}

#[test]
fn explicit_folder_entry_verifies_mounts_and_probes_real_namespace() {
    use groves_backend::engine::{Exec, Paths};
    use groves_core::definition::{LABEL_ID, LABEL_MANAGER, MANAGER_DISTROBOX};
    use groves_core::entry::{EntryRefusal, FolderError};
    use groves_core::jobs::Pin;
    use groves_kernel::GroveName;
    use std::process::Command;

    let temp = tempfile::tempdir().unwrap();
    let host_home = temp.path().join("home");
    let grove_home = host_home.join("Groves/work");
    let other_grove = host_home.join("Groves/other");
    let shared_projects = host_home.join("Projects");
    let special_dir = grove_home.join("my dir/café 日本語");
    let projects_mounted = grove_home.join("Projects");
    let project_sub = projects_mounted.join("alder");
    let regular_file = grove_home.join("README.md");
    std::fs::create_dir_all(&special_dir).unwrap();
    std::fs::create_dir_all(&other_grove).unwrap();
    std::fs::create_dir_all(&shared_projects).unwrap();
    std::fs::create_dir_all(&project_sub).unwrap();
    std::fs::write(&regular_file, "hi").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&other_grove, grove_home.join("escape-link")).unwrap();
        std::os::unix::fs::symlink(&special_dir, grove_home.join("in-scope-link")).unwrap();
    }

    let gid = "0123456789abcdef0123456789abcdef";
    let cid = "c9399125cedeeadaffe5715ad3cf0af8bfc8ea8963950ea61529ab56ab35a3a0";
    let pin = Pin {
        grove: Some(gid.to_owned()),
        container: cid.to_owned(),
    };
    let grove = GroveName::parse("work").unwrap();

    let inspect_json = serde_json::json!({
        "Id": cid,
        "Name": "work",
        "Mounts": [
            {
                "Type": "bind",
                "Source": grove_home.to_str().unwrap(),
                "Destination": grove_home.to_str().unwrap(),
                "RW": true
            },
            {
                "Type": "bind",
                "Source": shared_projects.to_str().unwrap(),
                "Destination": projects_mounted.to_str().unwrap(),
                "RW": true
            }
        ],
        "Config": {
            "Env": [format!("HOME={}", grove_home.to_str().unwrap())],
            "Labels": {
                LABEL_MANAGER: MANAGER_DISTROBOX,
                LABEL_ID: gid
            }
        }
    });
    let inspect_body = serde_json::to_vec(&inspect_json).unwrap();
    let version_body = fixture("version.json");

    // Fake Podman socket that executes real /bin/sh for exec probes and returns real exit codes.
    let sock = temp.path().join("podman.sock");
    let listener = UnixListener::bind(&sock).unwrap();
    type LastExec = Option<(Vec<u8>, i64)>;
    let last_exec: Arc<Mutex<LastExec>> = Arc::new(Mutex::new(None));
    let last_exec_srv = Arc::clone(&last_exec);
    let cid_owned = cid.to_owned();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            if reader.read_line(&mut first).is_err() || first.is_empty() {
                continue;
            }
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
            let method = parts.next().unwrap_or("");
            let target = parts.next().unwrap_or("");

            let send = |s: &mut std::os::unix::net::UnixStream, status: u16, resp: &[u8]| {
                write!(
                    s,
                    "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    resp.len()
                )
                .unwrap();
                s.write_all(resp).unwrap();
            };

            if method == "GET" && target.contains("/version") {
                send(&mut stream, 200, &version_body);
            } else if method == "GET" && target.contains(&format!("/containers/{cid_owned}/json")) {
                send(&mut stream, 200, &inspect_body);
            } else if method == "POST" && target.contains(&format!("/containers/{cid_owned}/exec"))
            {
                let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
                let cmd: Vec<String> = v["Cmd"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_str().unwrap().to_owned())
                    .collect();
                let out = Command::new(&cmd[0]).args(&cmd[1..]).output().unwrap();
                let code = i64::from(out.status.code().unwrap_or(1));
                *last_exec_srv.lock().unwrap() = Some((out.stdout, code));
                send(&mut stream, 200, br#"{"Id":"exec-1"}"#);
            } else if method == "POST" && target.contains("/exec/exec-1/start") {
                let (stdout, _) = last_exec_srv.lock().unwrap().clone().unwrap();
                let mut frames = Vec::new();
                if !stdout.is_empty() {
                    frames.push(1u8);
                    frames.extend_from_slice(&[0, 0, 0]);
                    frames.extend_from_slice(&u32::try_from(stdout.len()).unwrap().to_be_bytes());
                    frames.extend_from_slice(&stdout);
                }
                send(&mut stream, 200, &frames);
            } else if method == "GET" && target.contains("/exec/exec-1/json") {
                let (_, code) = last_exec_srv.lock().unwrap().clone().unwrap();
                let resp = format!(r#"{{"ExitCode":{code},"Running":false}}"#);
                send(&mut stream, 200, resp.as_bytes());
            } else {
                send(&mut stream, 404, &fixture("error-404.json"));
            }
        }
    });

    let paths = Paths {
        data_dir: temp.path().join("data"),
        host_data_dir: temp.path().join("data"),
        config_dir: temp.path().join("config"),
        home: host_home.clone(),
    };
    let exec = Exec::connect(&paths, Some(sock)).unwrap();

    // 1. Successful entry with spaces & non-ASCII directory name.
    let ok = exec
        .resolve_spec(&pin, &grove, Some(&special_dir), None)
        .unwrap();
    assert_eq!(
        ok.spec.working_dir.as_deref(),
        Some(special_dir.to_str().unwrap())
    );
    assert_eq!(ok.notice, None);

    // 2. Shared Projects overlay path succeeds inside the grove.
    let proj = exec
        .resolve_spec(&pin, &grove, Some(&project_sub), None)
        .unwrap();
    assert_eq!(
        proj.spec.working_dir.as_deref(),
        Some(project_sub.to_str().unwrap())
    );
    assert_eq!(proj.notice, None);

    // 3. Absent in-scope folder falls back strictly within the SAME grove with a visible notice.
    let missing = grove_home.join("does not exist/café");
    let fb = exec
        .resolve_spec(&pin, &grove, Some(&missing), None)
        .unwrap();
    assert_eq!(
        fb.spec.working_dir.as_deref(),
        Some(grove_home.to_str().unwrap())
    );
    let notice = fb.notice.expect("visible fallback notice");
    assert!(notice.contains("work"), "{notice}");
    assert!(notice.contains("does not exist/café"), "{notice}");

    // 4. Stale / replaced container ID -> refused (never opens host or different container).
    let stale_pin = Pin {
        grove: Some(gid.to_owned()),
        container: "b".repeat(64),
    };
    assert_eq!(
        exec.resolve_spec(&stale_pin, &grove, Some(&special_dir), None)
            .unwrap_err(),
        EntryRefusal::UnverifiableIdentity
    );

    // 5. Out-of-scope paths (another grove, host home, /etc) -> refused.
    assert_eq!(
        exec.resolve_spec(&pin, &grove, Some(&other_grove), None)
            .unwrap_err(),
        EntryRefusal::OutOfScope
    );
    assert_eq!(
        exec.resolve_spec(&pin, &grove, Some(&host_home), None)
            .unwrap_err(),
        EntryRefusal::OutOfScope
    );

    // 6. Traversal and relative paths -> refused.
    assert_eq!(
        exec.resolve_spec(&pin, &grove, Some(std::path::Path::new("relative")), None)
            .unwrap_err(),
        EntryRefusal::InvalidFolder(FolderError::NotAbsolute)
    );
    assert_eq!(
        exec.resolve_spec(&pin, &grove, Some(&grove_home.join("../other")), None)
            .unwrap_err(),
        EntryRefusal::InvalidFolder(FolderError::Traversal)
    );

    // 7. Non-directory file -> refused (not treated as missing).
    assert_eq!(
        exec.resolve_spec(&pin, &grove, Some(&regular_file), None)
            .unwrap_err(),
        EntryRefusal::NotDirectory
    );

    // 8. Symlink escape outside verified home -> refused; in-scope symlink resolves canonically.
    #[cfg(unix)]
    {
        assert_eq!(
            exec.resolve_spec(&pin, &grove, Some(&grove_home.join("escape-link")), None)
                .unwrap_err(),
            EntryRefusal::LinkEscape
        );
        assert_eq!(
            exec.resolve_spec(
                &pin,
                &grove,
                Some(&grove_home.join("escape-link/missing")),
                None
            )
            .unwrap_err(),
            EntryRefusal::LinkEscape
        );
        let in_scope = exec
            .resolve_spec(&pin, &grove, Some(&grove_home.join("in-scope-link")), None)
            .unwrap();
        assert_eq!(
            in_scope.spec.working_dir.as_deref(),
            Some(special_dir.to_str().unwrap())
        );
    }
}
