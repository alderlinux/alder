//! The jobs contract on the scripted fake: the same transcript a real service on a private bus
//! with a scripted Podman is held to (`groves-host`'s `tests/service.rs`), and the cases only the
//! fake can reach (creation, cancellation, the default).

use groves_core::conformance::{self, JobsEnv, StartScript, JOBS_TRACE};
use groves_core::fake::{Effect, FakeGroves};
use groves_core::jobs::{self, Outcome, Pace, Readiness, Selection, Unknown, Waited};
use groves_core::port::{GroveJobs, GroveState, PortError, Row};
use groves_kernel::GroveName;
use std::time::Duration;

fn name(n: &str) -> GroveName {
    GroveName::parse(n).expect("name")
}

fn fake() -> FakeGroves {
    FakeGroves::new(
        "/home/x/Groves",
        &[Row {
            name: "work".into(),
            image: "alpine".into(),
            state: "stopped".into(),
            updates: -1,
            is_default: false,
        }],
    )
}

/// Time that only moves when the wait pauses.
struct Clock(Duration);

impl Pace for Clock {
    fn elapsed(&mut self) -> Duration {
        self.0
    }
    fn pause(&mut self, step: Duration) {
        self.0 += step;
    }
}

struct Env<'a>(&'a FakeGroves);

impl JobsEnv for Env<'_> {
    fn hold(&self, on: bool) {
        self.0.hold_jobs(on);
        if !on {
            self.0.release_jobs();
        }
    }
    fn script_start(&self, how: StartScript) {
        self.0.script_effect(match how {
            StartScript::Works => Effect::Works,
            StartScript::Noop => Effect::Acknowledged,
            StartScript::HangsUp => Effect::Interrupted,
        });
    }
    fn restart(&self) {
        self.0.restart(2);
    }
}

#[test]
fn the_fake_produces_the_transcript_a_real_service_must() {
    let f = fake();
    let got = conformance::jobs_trace(&f, &Env(&f), &mut Clock(Duration::ZERO), &name("work"))
        .expect("the trace runs");
    assert_eq!(got, JOBS_TRACE.map(str::to_owned).to_vec());
}

#[test]
fn a_service_that_has_not_read_podman_is_starting_never_empty() {
    let f = fake();
    f.set_readiness(Readiness::Starting);
    let s = f.snapshot().expect("snapshot");
    assert_eq!(s.availability(), jobs::Availability::Cold);
    assert!(s.rows.is_empty());
    assert!(
        s.row(&name("work")).is_none(),
        "a name is not missing from a cold snapshot"
    );
    assert!(matches!(
        f.start_job(&Selection {
            name: name("work"),
            expect: None
        }),
        Err(PortError::Unavailable(_))
    ));
    f.set_readiness(Readiness::Failed("podman is not running".into()));
    assert!(matches!(
        f.snapshot().map(|s| s.availability()),
        Ok(jobs::Availability::Unavailable(_))
    ));
    f.set_readiness(Readiness::Ready);
    assert_eq!(
        f.snapshot().map(|s| s.availability()),
        Ok(jobs::Availability::ReadyWithData)
    );
    assert!(matches!(
        FakeGroves::unavailable().snapshot(),
        Err(PortError::Unavailable(_))
    ));
}

#[test]
fn a_watcher_hears_every_revision_and_none_after_it_is_dropped() {
    let f = fake();
    let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = std::rc::Rc::clone(&heard);
    let sub = f.watch_changes(Box::new(move |r| sink.borrow_mut().push(r)));
    let _ = f.snapshot();
    f.hold_jobs(true);
    f.start_job(&Selection {
        name: name("work"),
        expect: None,
    })
    .expect("job");
    f.release_jobs();
    let seen = heard.borrow().clone();
    assert!(seen.len() >= 3, "{seen:?}");
    assert!(
        seen.windows(2).all(|w| w[0] < w[1]),
        "strictly increasing: {seen:?}"
    );
    drop(sub);
    let n = heard.borrow().len();
    f.set_state(&name("work"), GroveState::Stopped, None);
    f.restart(9);
    assert_eq!(heard.borrow().len(), n);
}

#[test]
fn creation_is_a_job_that_is_observed_and_can_be_cancelled_before_it_is_committed() {
    let f = fake();
    f.hold_jobs(true);
    let h = f.create_curated(&name("rust"), "fedora").expect("job");
    // Never replaces, and a key is a key, not an image.
    assert!(matches!(
        f.create_curated(&name("work"), "fedora"),
        Err(PortError::NameTaken(_))
    ));
    assert!(matches!(
        f.create_curated(&name("other"), "docker.io/library/alpine:3.21"),
        Err(PortError::Refused(_))
    ));
    let s = f.snapshot().expect("snapshot");
    assert!(
        s.row(&name("rust")).is_none(),
        "not there until it is observed"
    );
    assert_eq!(s.job(h.serial).map(|j| j.cancellable), Some(true));
    // A request is not a completion.
    f.cancel(&h).expect("requested");
    let s = f.snapshot().expect("snapshot");
    assert_eq!(s.job(h.serial).map(|j| j.cancel_requested), Some(true));
    assert!(s.outcome(h.serial).is_none());
    f.release_jobs();
    let s = f.snapshot().expect("snapshot");
    assert_eq!(
        s.outcome(h.serial).map(|o| o.outcome.clone()),
        Some(Outcome::Cancelled)
    );
    assert!(
        s.row(&name("rust")).is_none(),
        "cancelled: nothing was made"
    );
    assert!(
        matches!(f.cancel(&h), Err(PortError::Refused(_))),
        "too late"
    );

    f.hold_jobs(false);
    let ok = f.create_curated(&name("rust"), "fedora").expect("job");
    assert_eq!(
        jobs::wait(&f, &ok, Duration::from_secs(5), &mut Clock(Duration::ZERO)),
        Waited::Outcome(Outcome::Success)
    );
    assert!(f.snapshot().expect("snapshot").row(&name("rust")).is_some());

    // A failed start is actionable: the step and a stable code.
    f.script_effect(Effect::Fails("no space left".into()));
    let bad = f
        .start_job(&Selection {
            name: name("rust"),
            expect: None,
        })
        .expect("job");
    assert!(matches!(
        jobs::wait(&f, &bad, Duration::from_secs(5), &mut Clock(Duration::ZERO)),
        Waited::Outcome(Outcome::Failure { step, code, .. }) if step == "start" && code == "engine"
    ));
}

#[test]
fn a_start_cannot_be_cancelled_and_a_foreign_job_is_not_found() {
    let f = fake();
    f.hold_jobs(true);
    let h = f
        .start_job(&Selection {
            name: name("work"),
            expect: None,
        })
        .expect("job");
    assert!(matches!(f.cancel(&h), Err(PortError::Refused(_))));
    let foreign = jobs::JobHandle {
        epoch: 99,
        serial: h.serial,
    };
    assert!(matches!(f.cancel(&foreign), Err(PortError::NotFound(_))));
}

#[test]
fn the_default_is_chosen_and_cleared_and_shown_in_the_next_revision() {
    let f = fake();
    let r0 = f.snapshot().expect("snapshot").revision;
    f.set_default(Some(&Selection {
        name: name("work"),
        expect: None,
    }))
    .expect("set");
    let s = f.snapshot().expect("snapshot");
    assert!(s.revision > r0);
    assert_eq!(s.row(&name("work")).map(|r| r.is_default), Some(true));
    f.set_default(None).expect("clear");
    assert_eq!(
        f.snapshot()
            .expect("snapshot")
            .row(&name("work"))
            .map(|r| r.is_default),
        Some(false)
    );
    assert!(matches!(
        f.set_default(Some(&Selection {
            name: name("ghost"),
            expect: None
        })),
        Err(PortError::NotFound(_))
    ));
}

#[test]
fn an_expired_record_is_unknown_and_a_stale_reply_is_not_a_result() {
    let f = fake();
    let h = f
        .start_job(&Selection {
            name: name("work"),
            expect: None,
        })
        .expect("job");
    f.expire_records();
    assert_eq!(
        jobs::wait(&f, &h, Duration::from_secs(1), &mut Clock(Duration::ZERO)),
        Waited::Unknown(Unknown::Expired)
    );
    // The deadline passing with the job still held is "still running", never done.
    f.hold_jobs(true);
    let held = f
        .stop_job(&Selection {
            name: name("work"),
            expect: None,
        })
        .expect("job");
    assert_eq!(
        jobs::wait(
            &f,
            &held,
            Duration::from_secs(2),
            &mut Clock(Duration::ZERO)
        ),
        Waited::Unknown(Unknown::StillRunning)
    );
}
