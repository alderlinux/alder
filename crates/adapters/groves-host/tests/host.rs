//! The host's rules, with a scripted Podman and a clock the test moves: no bus, no main loop, no
//! toolkit. What is checked: cold start to ready, one start for a start asked twice, idle expiry
//! (with work, with a window, with calls), reconnection after Podman goes away and comes back,
//! and the drain that lets work in flight end before the host leaves.

mod common;

use common::{Podman, GROVE};
use groves_host::host::{Config, Event, Exit, Host, Link};
use groves_host::iface::{Call, Reply};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

const IDLE: Duration = Duration::from_secs(30);
const RETRY: Duration = Duration::from_secs(2);

struct Rig {
    podman: Podman,
    host: Host<Sender<Event>>,
    rx: Receiver<Event>,
    base: Instant,
    /// Seconds the test's clock has moved.
    at: u64,
}

impl Rig {
    fn new(tag: &str, running: bool, down: bool) -> Self {
        let root = common::scratch(tag);
        let run = common::runtime_dir(&root);
        let podman = common::serve(&run.join("podman/podman.sock"), running);
        podman
            .down
            .store(down, std::sync::atomic::Ordering::Relaxed);
        let (tx, rx) = channel();
        let base = Instant::now();
        let host = Host::new(
            tx,
            Config {
                paths: common::paths(&root),
                socket: Some(podman.socket.clone()),
                idle: IDLE,
                retry: RETRY,
            },
            base,
        );
        Self {
            podman,
            host,
            rx,
            base,
            at: 0,
        }
    }

    fn now(&self) -> Instant {
        self.base + Duration::from_secs(self.at)
    }

    /// Handle events as they come until `done` or ten seconds pass.
    fn pump(&mut self, what: &str, done: impl Fn(&Host<Sender<Event>>) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !done(&self.host) {
            assert!(Instant::now() < end, "timed out waiting for {what}");
            if let Ok(event) = self.rx.recv_timeout(Duration::from_millis(50)) {
                let now = self.now();
                self.host.handle(event, now);
            }
        }
    }

    fn states(&self) -> Vec<(String, String)> {
        self.host
            .entries()
            .into_iter()
            .map(|e| (e.name, e.state.to_owned()))
            .collect()
    }

    fn call(&mut self, call: Call) -> Result<Reply, groves_host::iface::Fault> {
        let now = self.now();
        self.host.call(call, now, groves_host::host::new_id)
    }

    fn tick(&mut self) -> Option<Exit> {
        let now = self.now();
        self.host.tick(now)
    }
}

fn running(rig: &Rig) -> bool {
    rig.states() == [(GROVE.to_owned(), "running".to_owned())]
}

#[test]
fn a_cold_host_is_not_ready_then_answers_from_podman() {
    let mut rig = Rig::new("cold", true, false);
    // Before it has been started and has reached Podman nothing is known, and it says so.
    assert!(matches!(rig.call(Call::Resources), Err(f) if f.name.ends_with("NotReady")));
    assert!(matches!(rig.call(Call::Definitions), Err(f) if f.name.ends_with("NotReady")));
    assert_eq!(rig.call(Call::List), Ok(Reply::List(vec![])));
    rig.host.start();
    assert_eq!(rig.host.link(), &Link::Connecting);
    rig.pump("the first snapshot", Rig::ready_of);
    assert_eq!(rig.host.link(), &Link::Ready);
    assert!(running(&rig));
    let Ok(Reply::List(rows)) = rig.call(Call::List) else {
        panic!("a list");
    };
    assert_eq!(
        rows.first().map(|r| (r.0.as_str(), r.2.as_str())),
        Some((GROVE, "running"))
    );
    assert!(matches!(rig.call(Call::Resources), Ok(Reply::Resources(r)) if r.len() == 1));
    // An unknown grove is NotFound, and nothing is asked of Podman for it.
    assert!(matches!(rig.call(Call::Start("nope".into())), Err(f) if f.name.ends_with("NotFound")));
}

impl Rig {
    fn ready_of(host: &Host<Sender<Event>>) -> bool {
        host.directory().records.ready
    }
}

#[test]
fn a_start_asked_twice_is_one_start_and_ends_in_a_fresh_reading() {
    let mut rig = Rig::new("start", false, false);
    rig.host.start();
    rig.pump("the stopped grove", |h| {
        h.directory().records.ready && h.entries().first().map(|e| e.state) == Some("stopped")
    });
    rig.podman
        .start_ms
        .store(300, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(rig.call(Call::Start(GROVE.into())), Ok(Reply::Unit));
    assert!(rig.host.working());
    // The second request finds the machine already starting: it changes nothing.
    assert_eq!(rig.call(Call::Start(GROVE.into())), Ok(Reply::Unit));
    rig.pump("the grove running", |h| {
        !h.working() && h.entries().first().map(|e| e.state) == Some("running")
    });
    assert_eq!(rig.podman.count("POST", "/start"), 1);
    // Podman is the truth: the host reads it again after the start.
    let podman = &rig.podman;
    let again = || podman.count("GET", "/containers/json") >= 2;
    let end = Instant::now() + Duration::from_secs(5);
    while !again() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(again());
}

#[test]
fn a_stop_is_carried_out_and_podman_is_read_again() {
    let mut rig = Rig::new("stop", true, false);
    rig.host.start();
    rig.pump("running", |h| h.directory().records.ready);
    assert_eq!(rig.call(Call::Stop(GROVE.into())), Ok(Reply::Unit));
    rig.pump("stopped", |h| {
        !h.working() && h.entries().first().map(|e| e.state) == Some("stopped")
    });
    assert_eq!(rig.podman.count("POST", "/stop"), 1);
}

#[test]
fn the_host_leaves_after_the_idle_interval_and_not_before() {
    let mut rig = Rig::new("idle", true, false);
    rig.host.start();
    rig.pump("ready", Rig::ready_of);
    rig.at = 29;
    assert_eq!(rig.tick(), None);
    // A call is activity: the interval starts again from it.
    rig.at = 40;
    assert!(rig.call(Call::List).is_ok());
    rig.at = 69;
    assert_eq!(rig.tick(), None);
    rig.at = 70;
    assert_eq!(rig.tick(), Some(Exit::Idle));
}

#[test]
fn a_window_or_work_keeps_the_host_and_its_end_starts_the_interval() {
    let mut rig = Rig::new("hold", false, false);
    rig.host.start();
    rig.pump("stopped", |h| h.directory().records.ready);
    // A window.
    rig.host.window_opened();
    rig.at = 100;
    assert_eq!(rig.tick(), None);
    let now = rig.now();
    rig.host.window_closed(now);
    rig.at = 129;
    assert_eq!(rig.tick(), None);
    rig.at = 130;
    assert_eq!(rig.tick(), Some(Exit::Idle));
    // Work: a start that takes long keeps the host, however long the clock says.
    let mut rig = Rig::new("hold-work", false, false);
    rig.host.start();
    rig.pump("stopped", |h| h.directory().records.ready);
    rig.podman
        .start_ms
        .store(400, std::sync::atomic::Ordering::Relaxed);
    rig.call(Call::Start(GROVE.into())).expect("accepted");
    rig.at = 500;
    assert_eq!(rig.tick(), None, "work keeps it, whatever the clock");
    rig.pump("the start ended", |h| !h.working());
    // The interval runs from the end of the work, not from the last call.
    rig.at = 500;
    assert_eq!(rig.tick(), None);
    rig.at = 530;
    assert_eq!(rig.tick(), Some(Exit::Idle));
}

#[test]
fn podman_not_there_is_retried_not_papered_over() {
    let mut rig = Rig::new("away", true, true);
    rig.host.start();
    rig.pump("a failed connection", |h| {
        matches!(h.link(), Link::Failed(_))
    });
    let Link::Failed(words) = rig.host.link().clone() else {
        panic!("failed");
    };
    assert!(!words.is_empty());
    // Nothing is known and nothing is invented: the backup methods say NotReady.
    assert!(matches!(rig.call(Call::Definitions), Err(f) if f.name.ends_with("NotReady")));
    // Not before the pause, then again.
    rig.at = 1;
    assert_eq!(rig.tick(), None);
    assert_eq!(rig.host.link(), &Link::Failed(words));
    rig.podman
        .down
        .store(false, std::sync::atomic::Ordering::Relaxed);
    rig.at = 3;
    rig.tick();
    assert_eq!(rig.host.link(), &Link::Connecting);
    rig.pump("ready", Rig::ready_of);
    assert!(running(&rig));
}

#[test]
fn podman_restarting_is_followed_and_the_rows_are_what_it_then_says() {
    let mut rig = Rig::new("restart", true, false);
    rig.host.start();
    rig.pump("ready", Rig::ready_of);
    // Podman goes away; the grove is stopped while it is gone; an event arrives late.
    rig.podman
        .down
        .store(true, std::sync::atomic::Ordering::Relaxed);
    rig.podman
        .running
        .store(false, std::sync::atomic::Ordering::Relaxed);
    let now = rig.now();
    rig.host
        .handle(Event::Outcome(groves_service::Outcome::PodmanChanged), now);
    // The failed reading changes nothing: the last known rows stay, and it is asked again.
    rig.pump("the failed reading", |h| !h.working());
    std::thread::sleep(Duration::from_millis(300));
    while let Ok(e) = rig.rx.try_recv() {
        let now = rig.now();
        rig.host.handle(e, now);
    }
    assert!(running(&rig), "stale rows are kept, not guessed at");
    rig.at = 3;
    rig.tick();
    rig.podman
        .down
        .store(false, std::sync::atomic::Ordering::Relaxed);
    rig.at = 6;
    rig.tick();
    rig.pump("the stopped grove", |h| {
        h.entries().first().map(|e| e.state) == Some("stopped")
    });
}

#[test]
fn losing_the_bus_stops_admission_and_lets_work_end_before_the_host_leaves() {
    let mut rig = Rig::new("drain", false, false);
    rig.host.start();
    rig.pump("stopped", |h| h.directory().records.ready);
    rig.podman
        .start_ms
        .store(400, std::sync::atomic::Ordering::Relaxed);
    rig.call(Call::Start(GROVE.into())).expect("accepted");
    let now = rig.now();
    rig.host.handle(Event::Lost("the bus went".into()), now);
    assert!(!rig.host.admitting());
    // No new call is admitted, not even a read.
    assert!(matches!(rig.call(Call::List), Err(f) if f.name.ends_with("ServiceUnknown")));
    // The start in flight is not abandoned, and nothing else is begun.
    rig.at = 1000;
    assert_eq!(rig.tick(), None);
    rig.pump("the start ended", |h| !h.working());
    assert_eq!(rig.tick(), Some(Exit::Drained));
    assert_eq!(rig.podman.count("POST", "/start"), 1);
    assert_eq!(rig.podman.count("POST", "/stop"), 0);
}
