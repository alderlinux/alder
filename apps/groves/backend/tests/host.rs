//! The host's rules, with a scripted Podman and a clock the test moves: no bus, no main loop, no
//! toolkit. What is checked: cold start to ready, one start for a start asked twice, idle expiry
//! (with work, with a window, with calls), reconnection after Podman goes away and comes back,
//! and the drain that lets work in flight end before the host leaves.

mod common;

use common::{GROVE, Podman};
use groves_backend::host::iface::{Call, Reply};
use groves_backend::host::server::{Config, Event, Exit, Host, Link};
use groves_kernel::GroveId;
use groves_model::coordinator::{Intent, Outcome};
use std::sync::mpsc::{Receiver, Sender, channel};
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
        Self::build(tag, running, down, false)
    }

    /// The fixture container is a grove Groves made, so the reducer governs its Start.
    fn managed(tag: &str, running: bool) -> Self {
        Self::build(tag, running, false, true)
    }

    fn build(tag: &str, running: bool, down: bool, managed: bool) -> Self {
        let root = common::scratch(tag);
        if managed {
            common::define(&common::paths(&root));
        }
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
                epoch: 1,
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
        let end = Instant::now() + Duration::from_secs(25);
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

    fn call(&mut self, call: Call) -> Result<Reply, groves_backend::host::iface::Fault> {
        let now = self.now();
        self.host
            .call(call, now, groves_backend::host::server::new_id)
    }

    /// A call that is retried while the host says it has not read Podman quietly yet, as a
    /// client does with `NotReady`.
    fn call_when_ready(
        &mut self,
        call: &Call,
    ) -> Result<Reply, groves_backend::host::iface::Fault> {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            match self.call(call.clone()) {
                Err(f) if f.name.ends_with("NotReady") && Instant::now() < end => {
                    if let Ok(event) = self.rx.recv_timeout(Duration::from_millis(20)) {
                        let now = self.now();
                        self.host.handle(event, now);
                    }
                }
                other => return other,
            }
        }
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
    rig.host.connect();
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
    rig.host.connect();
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
    rig.host.connect();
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
    rig.host.connect();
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
    rig.host.connect();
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
    rig.host.connect();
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
    rig.host.connect();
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
    rig.host.connect();
    rig.pump("ready", Rig::ready_of);
    // Podman goes away; the grove is stopped while it is gone; an event arrives late.
    rig.podman
        .down
        .store(true, std::sync::atomic::Ordering::Relaxed);
    rig.podman
        .running
        .store(false, std::sync::atomic::Ordering::Relaxed);
    let now = rig.now();
    rig.host.handle(
        Event::Outcome(groves_backend::service::Outcome::PodmanChanged),
        now,
    );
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
    rig.host.connect();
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

fn id() -> GroveId {
    GroveId::parse(common::GROVE_ID).expect("id")
}

fn stopped(h: &Host<Sender<Event>>) -> bool {
    h.directory().records.ready && h.entries().first().map(|e| e.state) == Some("stopped")
}

/// Seen by the fake as an inspection of one container, by id.
fn inspections(rig: &Rig, id: &str) -> usize {
    rig.podman.count("GET", &format!("/containers/{id}/json"))
}

#[test]
fn a_managed_start_is_pinned_run_once_and_ends_in_a_fresh_inspection() {
    let mut rig = Rig::managed("managed", false);
    rig.host.connect();
    rig.pump("the stopped grove", stopped);
    rig.podman
        .start_ms
        .store(200, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(rig.call(Call::Start(GROVE.into())), Ok(Reply::Unit));
    // A racing start and an entry join the one job: at most one start for the container.
    let racing = rig.host.start(&id(), Intent::Entry).expect("joins");
    assert!(racing.is_some());
    assert_eq!(rig.call(Call::Start(GROVE.into())), Ok(Reply::Unit));
    rig.pump("the outcome", |h| h.last_outcome(&id()).is_some());
    assert_eq!(rig.host.last_outcome(&id()), Some(Outcome::Ready));
    assert_eq!(
        rig.podman
            .count("POST", &format!("/containers/{}/start", common::OLD_ID)),
        1
    );
    // The container was addressed by its full id, checked before and after the start.
    assert!(inspections(&rig, common::OLD_ID) >= 2);
    assert_eq!(
        rig.podman.count("POST", &format!("/containers/{GROVE}/")),
        0,
        "never by name"
    );
    rig.pump("the picture", |h| {
        !h.working() && h.entries().first().map(|e| e.state) == Some("running")
    });
}

#[test]
fn an_entry_for_a_running_grove_inspects_and_starts_nothing() {
    let mut rig = Rig::managed("entry", true);
    rig.host.connect();
    rig.pump("running", |h| h.directory().records.ready);
    assert!(
        rig.host
            .start(&id(), Intent::Entry)
            .expect("accepted")
            .is_some()
    );
    rig.pump("the outcome", |h| h.last_outcome(&id()).is_some());
    assert_eq!(rig.host.last_outcome(&id()), Some(Outcome::Ready));
    assert_eq!(rig.podman.count("POST", "/start"), 0);
}

#[test]
fn a_replacement_is_not_started_for_the_selection_of_the_original() {
    let mut rig = Rig::managed("replaced", false);
    rig.host.connect();
    rig.pump("the stopped grove", stopped);
    // The container is made again under the same name after it was read and before the start.
    rig.podman
        .replaced
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(rig.call(Call::Start(GROVE.into())), Ok(Reply::Unit));
    rig.pump("the outcome", |h| h.last_outcome(&id()).is_some());
    assert_eq!(rig.host.last_outcome(&id()), Some(Outcome::Failed));
    assert_eq!(
        rig.podman.count("POST", "/start"),
        0,
        "neither the old container nor the new one"
    );
    assert!(
        !rig.podman
            .running
            .load(std::sync::atomic::Ordering::Relaxed)
    );
    // Read again, the row is pinned to the replacement; a new start is for that one.
    assert_eq!(
        rig.call_when_ready(&Call::Start(GROVE.into())),
        Ok(Reply::Unit)
    );
    rig.pump("the second outcome", |h| {
        h.last_outcome(&id()) == Some(Outcome::Ready)
    });
    assert_eq!(
        rig.podman
            .count("POST", &format!("/containers/{}/start", common::NEW_ID)),
        1
    );
    assert_eq!(
        rig.podman
            .count("POST", &format!("/containers/{}/start", common::OLD_ID)),
        0
    );
}

#[test]
fn ga5_the_acceptance_of_a_start_is_not_its_success() {
    let mut rig = Rig::managed("noop", false);
    rig.host.connect();
    rig.pump("the stopped grove", stopped);
    // Podman answers the start and the container never runs.
    rig.podman
        .start_noop
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(rig.call(Call::Start(GROVE.into())), Ok(Reply::Unit));
    rig.pump("the outcome", |h| h.last_outcome(&id()).is_some());
    assert_eq!(rig.host.last_outcome(&id()), Some(Outcome::Failed));
    assert_eq!(rig.podman.count("POST", "/start"), 1);
    // The rows say what Podman says.
    rig.pump("the picture", |h| !h.working() && stopped(h));
}

#[test]
fn ga5_a_start_that_may_have_happened_is_unknown_and_is_not_repeated() {
    let mut rig = Rig::managed("unknown", false);
    rig.host.connect();
    rig.pump("the stopped grove", stopped);
    rig.podman
        .start_hangs_up
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(rig.call(Call::Start(GROVE.into())), Ok(Reply::Unit));
    rig.pump("the outcome", |h| h.last_outcome(&id()).is_some());
    assert_eq!(rig.host.last_outcome(&id()), Some(Outcome::Unknown));
    rig.podman
        .start_hangs_up
        .store(false, std::sync::atomic::Ordering::Relaxed);
    let starts = rig.podman.count("POST", "/start");
    // Not a licence to retry: later readings do not discharge it, and the host says so.
    rig.pump("the picture", |h| !h.working());
    let again = rig.call(Call::Start(GROVE.into()));
    assert!(
        matches!(&again, Err(f) if f.name.ends_with("NotReady")),
        "{again:?}"
    );
    assert_eq!(rig.podman.count("POST", "/start"), starts);
}

#[test]
fn a_stop_waits_for_nothing_it_may_break_and_a_start_in_flight_refuses_it() {
    let mut rig = Rig::managed("stop-busy", false);
    rig.host.connect();
    rig.pump("the stopped grove", stopped);
    rig.podman
        .start_ms
        .store(300, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(rig.call(Call::Start(GROVE.into())), Ok(Reply::Unit));
    let stop = rig.call(Call::Stop(GROVE.into()));
    assert!(
        matches!(&stop, Err(f) if f.name.ends_with("Refused")),
        "{stop:?}"
    );
    rig.pump("the outcome", |h| h.last_outcome(&id()).is_some());
    assert_eq!(rig.podman.count("POST", "/stop"), 0);
}

#[test]
fn a_stop_between_two_starts_is_read_before_the_second_is_decided() {
    let mut rig = Rig::managed("stop-start", true);
    rig.host.connect();
    rig.pump("running", |h| h.directory().records.ready);
    assert_eq!(rig.call(Call::Stop(GROVE.into())), Ok(Reply::Unit));
    // Until a reading made after the stop, the row believes nothing and admits nothing.
    let early = rig.call(Call::Start(GROVE.into()));
    assert!(
        matches!(&early, Err(f) if f.name.ends_with("NotReady")),
        "{early:?}"
    );
    // Then the row is made again from that reading, so Start starts and does not merely
    // inspect a container the reducer believed to be running.
    assert_eq!(
        rig.call_when_ready(&Call::Start(GROVE.into())),
        Ok(Reply::Unit)
    );
    rig.pump("ready", |h| h.last_outcome(&id()) == Some(Outcome::Ready));
    assert_eq!(rig.podman.count("POST", "/start"), 1);
}

#[test]
fn losing_the_bus_mid_start_leaves_the_outcome_unknown_and_follows_it_with_nothing() {
    let mut rig = Rig::managed("managed-drain", false);
    rig.host.connect();
    rig.pump("the stopped grove", stopped);
    rig.podman
        .start_ms
        .store(400, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(rig.call(Call::Start(GROVE.into())), Ok(Reply::Unit));
    let now = rig.now();
    rig.host.handle(Event::Lost("the bus went".into()), now);
    assert_eq!(rig.host.last_outcome(&id()), Some(Outcome::Unknown));
    rig.pump("the start ended", |h| !h.working());
    assert_eq!(rig.tick(), Some(Exit::Drained));
    // The start in flight ran to its end; the inspection that would follow it was not issued,
    // and nothing was stopped.
    assert_eq!(rig.podman.count("POST", "/start"), 1);
    assert_eq!(rig.podman.count("POST", "/stop"), 0);
    assert!(
        rig.podman
            .running
            .load(std::sync::atomic::Ordering::Relaxed)
    );
    assert_eq!(rig.host.last_outcome(&id()), Some(Outcome::Unknown));
}
