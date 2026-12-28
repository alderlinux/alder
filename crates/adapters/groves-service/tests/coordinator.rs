//! The coordinator and its jobs run with no GTK, no display and no Podman: this crate links none
//! of them (`cargo tree -p groves-service` names no toolkit), and a scripted socket stands in
//! for Podman. What is checked: a connection, a refresh and a reconciliation; a command the
//! machine decides, carried out by a job that reports to a plain channel; and the failures
//! (no socket, a refused stop, an event the machine refuses) leaving the roster as it was.

use groves_engine::{Engine, EngineError, Paths};
use groves_kernel::{Command, Event, State};
use groves_podman::Error as PodmanError;
use groves_service::roster::{self, Grove};
use groves_service::{Outcome, jobs, snapshot};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const VERSION: &str = include_str!("../../groves-podman/tests/fixtures/version.json");
const INFO: &str = include_str!("../../groves-podman/tests/fixtures/info.json");
const LIST: &str = include_str!("../../groves-podman/tests/fixtures/list.json");
const IMAGES: &str = include_str!("../../groves-podman/tests/fixtures/images.json");

/// Podman as a script: what is asked, and what the stop gets.
struct Fake {
    socket: PathBuf,
    seen: Arc<Mutex<Vec<String>>>,
}

fn serve(tag: &str, stop_status: u16) -> Fake {
    let socket =
        std::env::temp_dir().join(format!("groves-service-{tag}-{}.sock", std::process::id()));
    std::fs::remove_file(&socket).ok();
    let listener = UnixListener::bind(&socket).unwrap();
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
            reader.read_exact(&mut vec![0u8; len]).unwrap();
            let mut parts = first.split_whitespace();
            let (method, target) = (parts.next().unwrap(), parts.next().unwrap());
            log.lock().unwrap().push(format!("{method} {target}"));
            let (status, body) = if target.contains("/version") {
                (200, VERSION)
            } else if target.contains("/info") {
                (200, INFO)
            } else if target.contains("/containers/json") {
                (200, LIST)
            } else if target.contains("/images/json") {
                (200, IMAGES)
            } else if target.contains("/stop") {
                (
                    stop_status,
                    r#"{"cause":"x","message":"the container would not stop","response":500}"#,
                )
            } else {
                (
                    404,
                    r#"{"cause":"x","message":"not scripted","response":404}"#,
                )
            };
            write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    Fake { socket, seen }
}

fn paths(tag: &str) -> Paths {
    let root = std::env::temp_dir().join(format!("groves-service-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    Paths {
        data_dir: root.join("data/groves"),
        host_data_dir: root.join("data/groves"),
        config_dir: root.join("config/groves"),
        home,
    }
}

fn next(rx: &Receiver<Outcome>) -> Outcome {
    rx.recv_timeout(Duration::from_secs(10))
        .expect("an outcome")
}

fn connect(tag: &str, stop_status: u16) -> (Fake, Arc<Engine>) {
    let fake = serve(tag, stop_status);
    let engine = Engine::connect(paths(tag), Some(fake.socket.clone())).expect("connect");
    (fake, Arc::new(engine))
}

type Channel = (Sender<Outcome>, Receiver<Outcome>);

/// Refresh and merge: the roster holds the one container Podman reports, running.
fn roster_of(engine: &Arc<Engine>) -> (Vec<Grove>, Channel) {
    let (tx, rx) = channel();
    jobs::refresh(engine.clone(), tx.clone());
    let Outcome::Snapshot(Ok((_, snap))) = next(&rx) else {
        panic!("expected a snapshot");
    };
    let mut groves = Vec::new();
    roster::merge(&mut groves, snap.reconciled, None, true, &tx);
    (groves, (tx, rx))
}

#[test]
fn it_connects_refreshes_and_reconciles_without_a_toolkit() {
    let (fake, engine) = connect("reconcile", 204);
    let again = Engine::connect(paths("again"), Some(fake.socket.clone()));
    assert!(matches!(jobs::connected(again), Outcome::Connected(Ok(_))));
    let (groves, _) = roster_of(&engine);
    assert_eq!(groves.len(), 1);
    let g = groves.first().unwrap();
    assert_eq!(g.def.name.to_string(), "groves-fixture");
    assert!(matches!(g.state, State::Running));
    assert_eq!(roster::running_names(&groves), ["groves-fixture"]);
    // What the bus would publish, and what its first publication announces: the grove changed
    // (it is new) and its resources changed (they are new).
    let rows = snapshot::entries(&groves, None);
    assert_eq!(rows.first().map(|r| r.state), Some("running"));
    assert_eq!(snapshot::announcements(&[], &rows).len(), 2);
    assert!(
        fake.seen
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains("/containers/json"))
    );
}

#[test]
fn a_stop_is_decided_by_the_machine_and_carried_out_by_a_job() {
    let (fake, engine) = connect("stop", 204);
    let (mut groves, (tx, rx)) = roster_of(&engine);
    let id = groves.first().unwrap().def.id.clone();
    let command = roster::apply(&mut groves, &id, Event::Stop);
    assert_eq!(command, Some(Command::StopContainer));
    assert!(matches!(groves.first().unwrap().state, State::Stopped));
    jobs::stop(engine, tx, "groves-fixture".into());
    // The stop worked: no toast, and the picture is asked to refresh.
    assert!(matches!(next(&rx), Outcome::PodmanChanged));
    assert!(
        fake.seen
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.starts_with("POST") && l.contains("/stop"))
    );
}

#[test]
fn a_refused_stop_is_a_toast_and_the_machine_can_be_told_to_look_again() {
    let (_fake, engine) = connect("refused", 500);
    let (mut groves, (tx, rx)) = roster_of(&engine);
    let id = groves.first().unwrap().def.id.clone();
    roster::apply(&mut groves, &id, Event::Stop);
    jobs::stop(engine, tx, "groves-fixture".into());
    let Outcome::Toast(words) = next(&rx) else {
        panic!("expected a toast");
    };
    assert!(
        words.starts_with("Could not stop groves-fixture"),
        "{words}"
    );
    assert!(matches!(next(&rx), Outcome::PodmanChanged));
    // Podman still says running: reconciliation brings the grove back to what is observed.
    let (tx2, rx2) = channel();
    jobs::refresh(
        Engine::connect(paths("refused-2"), Some(_fake.socket.clone()))
            .map(Arc::new)
            .unwrap(),
        tx2.clone(),
    );
    let Outcome::Snapshot(Ok((_, snap))) = next(&rx2) else {
        panic!("expected a snapshot");
    };
    roster::merge(&mut groves, snap.reconciled, None, true, &tx2);
    assert!(matches!(groves.first().unwrap().state, State::Running));
}

#[test]
fn an_unreachable_podman_is_a_diagnosis_and_decides_nothing() {
    let missing = std::env::temp_dir().join("groves-service-no-such.sock");
    let failed = Engine::connect(paths("missing"), Some(missing));
    assert!(matches!(
        failed,
        Err(EngineError::Podman(PodmanError::NoSocket(_)))
    ));
    let Outcome::Connected(Err(diagnosis)) = jobs::connected(failed) else {
        panic!("expected a diagnosis");
    };
    assert!(!diagnosis.title.is_empty() && !diagnosis.text.is_empty());
    // With no engine nothing is listed, so nothing can be started or stopped.
    let mut groves: Vec<Grove> = Vec::new();
    let unknown = groves_kernel::GroveId::parse(&"ab".repeat(16)).unwrap();
    assert_eq!(roster::apply(&mut groves, &unknown, Event::Start), None);
}

#[test]
fn an_event_the_machine_refuses_changes_nothing() {
    let (_fake, engine) = connect("refuse", 204);
    let (mut groves, _) = roster_of(&engine);
    let id = groves.first().unwrap().def.id.clone();
    // A running grove cannot be started again.
    assert_eq!(roster::apply(&mut groves, &id, Event::Start), None);
    assert!(matches!(groves.first().unwrap().state, State::Running));
}

#[test]
fn adopted_boxes_are_never_saved() {
    let (_fake, engine) = connect("adopted", 204);
    let (groves, _) = roster_of(&engine);
    assert!(groves.first().unwrap().def.adopted);
    assert!(roster::defs_to_save(&groves).is_empty());
    assert_eq!(snapshot::definitions(&groves).len(), 1);
}
