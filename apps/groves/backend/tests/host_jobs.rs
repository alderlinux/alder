//! The jobs contract of version 4 on the host, with a scripted Podman and a clock the test moves:
//! no bus and no toolkit. What is checked: cold, failed, empty and full snapshots; a start or a
//! stop that ends only in a fresh reading; an acknowledgement that is not success; joins and
//! busy refusals; identity pins; creation's failure path and its record; cancellation as a request;
//! the default; record expiry; the drain.

mod common;

use common::{GROVE, Podman};
use groves_backend::host::iface::{Call, Fault, Reply};
use groves_backend::host::server::{Config, Event, Host, Link};
use groves_core::jobs::{
    Availability, JobHandle, Operation, Outcome, Phase, Readiness, Snapshot, wire,
};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

struct Rig {
    podman: Podman,
    host: Host<Sender<Event>>,
    rx: Receiver<Event>,
    base: Instant,
    at: u64,
    paths: groves_backend::engine::Paths,
}

impl Rig {
    fn new(tag: &str, running: bool, managed: bool) -> Self {
        let root = common::scratch(tag);
        if managed {
            common::define(&common::paths(&root));
        }
        let run = common::runtime_dir(&root);
        let podman = common::serve(&run.join("podman/podman.sock"), running);
        let (tx, rx) = channel();
        let base = Instant::now();
        let paths = common::paths(&root);
        let host = Host::new(
            tx,
            Config {
                paths: paths.clone(),
                epoch: 7,
                socket: Some(podman.socket.clone()),
                idle: Duration::from_secs(30),
                retry: Duration::from_secs(2),
            },
            base,
        );
        Self {
            podman,
            host,
            rx,
            base,
            at: 0,
            paths,
        }
    }

    fn now(&self) -> Instant {
        self.base + Duration::from_secs(self.at)
    }

    fn step(&mut self) {
        if let Ok(event) = self.rx.recv_timeout(Duration::from_millis(20)) {
            let now = self.now();
            self.host.handle(event, now);
        }
    }

    fn until(&mut self, what: &str, mut done: impl FnMut(&mut Rig) -> bool) {
        let end = Instant::now() + Duration::from_secs(25);
        while !done(self) {
            assert!(Instant::now() < end, "timed out waiting for {what}");
            self.step();
        }
    }

    fn snapshot(&mut self) -> Snapshot {
        let now = self.now();
        self.host.snapshot(now)
    }

    fn call(&mut self, call: Call) -> Result<Reply, Fault> {
        let now = self.now();
        self.host
            .call(call, now, groves_backend::host::server::new_id)
    }

    fn ready(&mut self) {
        self.host.connect();
        self.until("the first reading", |r| {
            r.snapshot().readiness == Readiness::Ready
        });
    }

    fn state(&mut self) -> Option<String> {
        self.snapshot()
            .rows
            .first()
            .map(|r| r.state.word().to_owned())
    }

    /// A job of the contract, asked until the host has read Podman quietly for the grove.
    fn job(&mut self, call: Call) -> JobHandle {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            match self.call(call.clone()) {
                Ok(Reply::Job(epoch, serial)) => return JobHandle { epoch, serial },
                Err(f) if f.name.ends_with("NotReady") && Instant::now() < end => self.step(),
                other => panic!("a job was expected: {other:?}"),
            }
        }
    }

    fn outcome_of(&mut self, h: &JobHandle) -> Outcome {
        self.until("the job's outcome", |r| {
            r.snapshot().outcome(h.serial).is_some()
        });
        self.snapshot()
            .outcome(h.serial)
            .map(|f| f.outcome.clone())
            .expect("a record")
    }

    fn pin(&mut self) -> String {
        self.snapshot()
            .rows
            .first()
            .and_then(|r| r.pin.as_ref().map(groves_core::jobs::Pin::text))
            .expect("a pin")
    }
}

fn start(expect: &str) -> Call {
    Call::StartJob(GROVE.into(), expect.into())
}

fn stop(expect: &str) -> Call {
    Call::StopJob(GROVE.into(), expect.into())
}

fn code_of(o: &Outcome) -> (&str, &str) {
    match o {
        Outcome::Failure { step, code, .. } => (step, code),
        _ => ("", ""),
    }
}

#[test]
fn cold_failed_empty_and_full_are_four_different_answers() {
    // Cold: nothing has been read, and the rows are not "none".
    let mut rig = Rig::new("jobs-cold", true, true);
    let cold = rig.snapshot();
    assert_eq!(cold.availability(), Availability::Cold);
    assert!(
        cold.rows.is_empty()
            && cold
                .row(&groves_kernel::GroveName::parse(GROVE).expect("n"))
                .is_none()
    );
    assert!(matches!(rig.call(start("")), Err(f) if f.name.ends_with("NotReady")));
    assert!(
        matches!(rig.call(Call::SetDefault(GROVE.into(), String::new())), Err(f) if f.name.ends_with("NotReady"))
    );
    // Full.
    rig.ready();
    assert_eq!(rig.snapshot().availability(), Availability::ReadyWithData);
    // Over the wire too.
    let Ok(Reply::Snapshot(w)) = rig.call(Call::Snapshot) else {
        panic!("a snapshot")
    };
    let read = wire::decode(w).expect("decodes");
    assert_eq!(read.epoch, 7);
    assert_eq!(read.rows.len(), 1);

    // Empty: read, and Podman has none.
    let mut rig = Rig::new("jobs-empty", true, false);
    rig.podman.empty.store(true, Ordering::Relaxed);
    rig.ready();
    assert_eq!(rig.snapshot().availability(), Availability::ReadyEmpty);

    // Failed: Podman cannot be reached, and that is not an empty list.
    let mut rig = Rig::new("jobs-failed", true, false);
    rig.podman.down.store(true, Ordering::Relaxed);
    rig.host.connect();
    rig.until("the failure", |r| matches!(r.host.link(), Link::Failed(_)));
    assert!(matches!(
        rig.snapshot().availability(),
        Availability::Unavailable(_)
    ));
}

#[test]
fn a_managed_start_is_a_job_that_ends_only_in_a_fresh_reading() {
    let mut rig = Rig::new("jobs-start", false, true);
    rig.ready();
    let pin = rig.pin();
    rig.podman.start_gate.store(true, Ordering::Relaxed);
    let before = rig.snapshot().revision;
    let h = rig.job(start(&pin));
    assert_eq!(h.epoch, 7);
    // Asked again, it is the same job; a stop is refused while it runs.
    assert_eq!(rig.job(start(&pin)), h);
    assert!(matches!(rig.call(stop(&pin)), Err(f) if f.name.ends_with("Refused")));
    let held = rig.snapshot();
    assert!(held.revision > before);
    let job = held.job(h.serial).expect("active");
    assert_eq!(job.operation, Operation::Start);
    assert_eq!(job.phase, Phase::Running);
    assert!(!job.cancellable);
    assert!(held.outcome(h.serial).is_none(), "nothing is success yet");
    rig.podman.start_gate.store(false, Ordering::Relaxed);
    assert_eq!(rig.outcome_of(&h), Outcome::Success);
    assert_eq!(rig.state().as_deref(), Some("running"));
    assert_eq!(rig.podman.count("POST", "/start"), 1);
    // Asked again while it is running: a new job, still observed, no second start.
    let again = rig.job(start(&pin));
    assert_ne!(again.serial, h.serial);
    assert_eq!(rig.outcome_of(&again), Outcome::Success);
    assert_eq!(rig.podman.count("POST", "/start"), 1);
}

#[test]
fn an_acknowledged_start_that_runs_nothing_is_a_failure_with_a_step_and_a_code() {
    let mut rig = Rig::new("jobs-noop", false, true);
    rig.ready();
    let pin = rig.pin();
    rig.podman.start_noop.store(true, Ordering::Relaxed);
    let h = rig.job(start(&pin));
    let outcome = rig.outcome_of(&h);
    assert_eq!(code_of(&outcome), ("start", "engine"), "{outcome:?}");
    assert_eq!(rig.state().as_deref(), Some("stopped"));
}

#[test]
fn a_start_that_may_have_happened_is_unknown_and_the_grove_admits_nothing_more() {
    let mut rig = Rig::new("jobs-unknown", false, true);
    rig.ready();
    let pin = rig.pin();
    rig.podman.start_hangs_up.store(true, Ordering::Relaxed);
    let h = rig.job(start(&pin));
    assert_eq!(code_of(&rig.outcome_of(&h)), ("start", "unknown"));
    rig.podman.start_hangs_up.store(false, Ordering::Relaxed);
    let starts = rig.podman.count("POST", "/start");
    for _ in 0..30 {
        rig.step();
    }
    assert!(matches!(rig.call(start(&pin)), Err(f) if f.name.ends_with("NotReady")));
    assert_eq!(rig.podman.count("POST", "/start"), starts, "never repeated");
}

#[test]
fn an_adopted_box_starts_and_stops_through_jobs_observed_the_same_way() {
    // The fixture without a definition is an adopted box: no reducer row, the lifecycle machine.
    let mut rig = Rig::new("jobs-adopted", false, false);
    rig.ready();
    let row = rig.snapshot().rows.first().cloned().expect("a row");
    assert_eq!(row.kind, groves_core::jobs::Kind::Adopted);
    let pin = row.pin.expect("pin").text();
    assert!(pin.starts_with("adopted:"));
    let h = rig.job(start(&pin));
    assert_eq!(rig.outcome_of(&h), Outcome::Success);
    assert_eq!(rig.state().as_deref(), Some("running"));
    let s = rig.job(stop(&pin));
    assert_eq!(rig.outcome_of(&s), Outcome::Success);
    assert_eq!(rig.state().as_deref(), Some("stopped"));
    assert_eq!(rig.podman.count("POST", "/stop"), 1);
    // Stopping what is stopped is still a job and still a reading.
    let again = rig.job(stop(&pin));
    assert_eq!(rig.outcome_of(&again), Outcome::Success);
}

#[test]
fn a_selection_is_refused_when_the_grove_is_not_the_one_selected() {
    let mut rig = Rig::new("jobs-pin", false, true);
    rig.ready();
    let other = format!("{}:{}", "ee".repeat(16), "ee".repeat(32));
    assert!(matches!(rig.call(start(&other)), Err(f) if f.name.ends_with("Refused")));
    assert!(matches!(rig.call(start("nonsense")), Err(f) if f.name.ends_with("InvalidArgs")));
    assert!(
        matches!(rig.call(Call::StartJob("ghost".into(), String::new())), Err(f) if f.name.ends_with("NotFound"))
    );
    assert_eq!(rig.podman.count("POST", "/start"), 0);
}

#[test]
fn creation_that_fails_is_a_record_with_its_step_and_a_name_in_use_is_refused() {
    let mut rig = Rig::new("jobs-create", false, true);
    rig.ready();
    // A key is a key, never an image; a name in use is not replaced.
    assert!(
        matches!(rig.call(Call::CreateCurated("rust".into(), "quay.io/x/y:1".into())), Err(f) if f.name.ends_with("Refused"))
    );
    assert!(
        matches!(rig.call(Call::CreateCurated(GROVE.into(), "alpine".into())), Err(f) if f.name.ends_with("NameTaken"))
    );
    assert!(
        matches!(rig.call(Call::CreateCurated("Not A Name".into(), "alpine".into())), Err(f) if f.name.ends_with("Refused"))
    );
    // The scripted Podman cannot pull or make anything: the job fails, and says where.
    let h = rig.job(Call::CreateCurated("rust".into(), "alpine".into()));
    let early = rig.snapshot();
    assert!(
        early.outcome(h.serial).is_some() || early.job(h.serial).is_some_and(|j| j.cancellable)
    );
    let outcome = rig.outcome_of(&h);
    let (step, code) = code_of(&outcome);
    assert_eq!((step, code), ("create", "engine"), "{outcome:?}");
    if let Outcome::Failure { message, .. } = &outcome {
        assert!(!message.is_empty() && message.len() <= 200 && !message.contains('\n'));
    }
}

#[test]
fn cancellation_is_a_request_for_creation_only_and_a_foreign_job_is_unknown() {
    let mut rig = Rig::new("jobs-cancel", false, true);
    rig.ready();
    let pin = rig.pin();
    rig.podman.start_gate.store(true, Ordering::Relaxed);
    let h = rig.job(start(&pin));
    assert!(
        matches!(rig.call(Call::Cancel(h.epoch, h.serial)), Err(f) if f.name.ends_with("Refused"))
    );
    assert!(
        matches!(rig.call(Call::Cancel(h.epoch + 1, h.serial)), Err(f) if f.name.ends_with("NotFound"))
    );
    assert!(matches!(rig.call(Call::Cancel(h.epoch, 999)), Err(f) if f.name.ends_with("NotFound")));
    rig.podman.start_gate.store(false, Ordering::Relaxed);
    assert_eq!(rig.outcome_of(&h), Outcome::Success);
    assert!(
        matches!(rig.call(Call::Cancel(h.epoch, h.serial)), Err(f) if f.name.ends_with("Refused")),
        "too late"
    );
}

#[test]
fn the_default_is_stored_before_the_reply_and_shown_in_the_next_revision() {
    let mut rig = Rig::new("jobs-default", true, true);
    rig.ready();
    let pin = rig.pin();
    let before = rig.snapshot().revision;
    assert_eq!(
        rig.call(Call::SetDefault(GROVE.into(), pin)),
        Ok(Reply::Unit)
    );
    // Committed when it answers.
    assert_eq!(
        groves_backend::engine::default_name(&rig.paths).as_deref(),
        Some(GROVE)
    );
    let s = rig.snapshot();
    assert!(s.revision > before);
    assert_eq!(s.rows.first().map(|r| r.is_default), Some(true));
    assert_eq!(
        rig.call(Call::SetDefault(String::new(), String::new())),
        Ok(Reply::Unit)
    );
    assert_eq!(groves_backend::engine::default_name(&rig.paths), None);
    assert_eq!(
        rig.snapshot().rows.first().map(|r| r.is_default),
        Some(false)
    );
}

#[test]
fn a_record_lives_for_the_idle_interval_and_its_expiry_is_a_revision() {
    let mut rig = Rig::new("jobs-expire", false, true);
    rig.ready();
    let pin = rig.pin();
    let h = rig.job(start(&pin));
    assert_eq!(rig.outcome_of(&h), Outcome::Success);
    let held = rig.snapshot();
    rig.at += 29;
    assert_eq!(rig.snapshot().revision, held.revision, "nothing changed");
    rig.at += 2;
    let gone = rig.snapshot();
    assert!(gone.outcome(h.serial).is_none());
    assert!(gone.revision > held.revision, "expiry is visible");
}

#[test]
fn the_bus_lost_mid_start_ends_the_waiting_job_unknown_and_never_success() {
    let mut rig = Rig::new("jobs-drain", false, true);
    rig.ready();
    let pin = rig.pin();
    rig.podman.start_gate.store(true, Ordering::Relaxed);
    let h = rig.job(start(&pin));
    let now = rig.now();
    rig.host.handle(Event::Lost("test".into()), now);
    rig.podman.start_gate.store(false, Ordering::Relaxed);
    rig.until("the host to drain", |r| {
        let now = r.now();
        r.host.tick(now).is_some()
    });
    let outcome = rig.snapshot().outcome(h.serial).map(|f| f.outcome.clone());
    assert!(
        !matches!(outcome, Some(Outcome::Success)),
        "never success after the bus is lost: {outcome:?}"
    );
    assert_eq!(
        rig.podman.count("POST", "/stop"),
        0,
        "nothing is stopped blindly"
    );
}
