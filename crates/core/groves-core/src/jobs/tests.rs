use super::*;

fn name(n: &str) -> GroveName {
    GroveName::parse(n).expect("name")
}

fn snap(epoch: u64, readiness: Readiness) -> Snapshot {
    Snapshot {
        epoch,
        revision: Revision(0),
        readiness,
        rows: Vec::new(),
        jobs: Vec::new(),
        finished: Vec::new(),
    }
}

fn row(n: &str) -> SnapshotRow {
    SnapshotRow {
        name: name(n),
        image: "alpine".into(),
        state: GroveState::Stopped,
        updates: None,
        is_default: false,
        kind: Kind::Managed,
        pin: Pin::parse(&format!("{}:{}", "ab".repeat(16), "cd".repeat(32))),
    }
}

#[test]
fn four_states_are_four_things() {
    assert_eq!(
        snap(1, Readiness::Starting).availability(),
        Availability::Cold
    );
    assert_eq!(
        snap(1, Readiness::Failed("no podman".into())).availability(),
        Availability::Unavailable("no podman".into())
    );
    assert_eq!(
        snap(1, Readiness::Ready).availability(),
        Availability::ReadyEmpty
    );
    let mut with = snap(1, Readiness::Ready);
    with.rows.push(row("work"));
    assert_eq!(with.availability(), Availability::ReadyWithData);
    // A name is missing only from a ready snapshot.
    let mut cold = snap(1, Readiness::Starting);
    cold.rows.push(row("work"));
    assert!(cold.row(&name("work")).is_none());
    assert!(with.row(&name("work")).is_some());
    assert!(matches!(
        snap(1, Readiness::Other("later".into())).availability(),
        Availability::Unknown(_)
    ));
}

#[test]
fn a_pin_is_the_text_of_the_expect_argument() {
    let managed = format!("{}:{}", "ab".repeat(16), "cd".repeat(32));
    let adopted = format!("adopted:{}", "cd".repeat(32));
    for text in [&managed, &adopted] {
        assert_eq!(
            Pin::parse(text).map(|p| p.text()).as_deref(),
            Some(text.as_str())
        );
    }
    for bad in [
        "",
        "adopted:abc",
        "x:y",
        &format!("short:{}", "cd".repeat(32)),
    ] {
        assert!(Pin::parse(bad).is_none(), "{bad}");
    }
}

#[test]
fn the_wire_round_trips_and_unknown_words_are_carried() {
    let mut s = snap(7, Readiness::Ready);
    s.revision = Revision(3);
    s.rows.push(row("work"));
    s.jobs.push(JobView {
        serial: 4,
        operation: Operation::Create,
        target: name("rust"),
        phase: Phase::Cancelling,
        step: "Downloading".into(),
        detail: "layer 2".into(),
        done: 2,
        total: None,
        cancellable: true,
        cancel_requested: true,
    });
    s.finished.push(Finished {
        serial: 3,
        operation: Operation::Start,
        target: name("work"),
        outcome: Outcome::Failure {
            step: "verify".into(),
            code: "not-observed".into(),
            message: "not running".into(),
        },
    });
    assert_eq!(wire::decode(wire::encode(&s)), Ok(s.clone()));
    let mut later = wire::encode(&s);
    later.2 = "warming".into();
    later.5.push((
        9,
        "migrate".into(),
        "work".into(),
        "dancing".into(),
        String::new(),
        String::new(),
        0,
        0,
        false,
        false,
    ));
    let read = wire::decode(later).expect("decodes");
    assert_eq!(read.readiness, Readiness::Other("warming".into()));
    assert_eq!(
        read.jobs.last().map(|j| j.operation.clone()),
        Some(Operation::Other("migrate".into()))
    );
    // A name that is not a grove's is malformed, not skipped.
    let mut bad = wire::encode(&s);
    bad.4.push((
        "Not A Name".into(),
        String::new(),
        "stopped".into(),
        -1,
        false,
        "managed".into(),
        String::new(),
    ));
    assert!(wire::decode(bad).is_err());
}

#[test]
fn the_board_joins_the_same_operation_and_refuses_another() {
    let now = Duration::ZERO;
    let mut b = Board::new(5);
    let work = name("work");
    let Some(Admission::New(first)) = b.admit(Operation::Start, &work, "k1", false) else {
        panic!("admitted")
    };
    assert_eq!(
        first,
        JobHandle {
            epoch: 5,
            serial: 1
        }
    );
    assert_eq!(
        b.admit(Operation::Start, &work, "k1", false),
        Some(Admission::Joined(first))
    );
    assert_eq!(
        b.admit(Operation::Stop, &work, "k1", false),
        Some(Admission::Busy(first))
    );
    // Another grove is another job; serials are not reused after the first ends.
    b.finish(1, Outcome::Success, now);
    let Some(Admission::New(next)) = b.admit(Operation::Start, &work, "k1", false) else {
        panic!("admitted")
    };
    assert_eq!(next.serial, 2);
    assert_eq!(b.outcomes().len(), 1);
    // Finished twice is recorded once.
    b.finish(1, Outcome::Cancelled, now);
    assert_eq!(b.outcomes().len(), 1);
}

#[test]
fn cancellation_is_a_request_and_only_while_it_can_take_effect() {
    let now = Duration::ZERO;
    let mut b = Board::new(1);
    let _ = b.admit(Operation::Create, &name("a"), "ka", true);
    let _ = b.admit(Operation::Start, &name("b"), "kb", false);
    assert_eq!(b.request_cancel(2), Err(CancelRefusal::NotCancellable));
    assert_eq!(b.request_cancel(99), Err(CancelRefusal::Unknown));
    assert_eq!(b.request_cancel(1), Ok(()));
    // Not completed by asking.
    assert!(b.busy());
    assert_eq!(b.views().first().map(|v| v.cancel_requested), Some(true));
    b.finish(1, Outcome::Cancelled, now);
    assert_eq!(b.request_cancel(1), Err(CancelRefusal::TooLate));
    // Past the point of no return a create is no longer cancellable.
    let _ = b.admit(Operation::Create, &name("c"), "kc", true);
    b.verifying(3);
    assert_eq!(b.request_cancel(3), Err(CancelRefusal::NotCancellable));
}

#[test]
fn records_expire_and_an_expired_record_is_unknown_never_success() {
    let t0 = Duration::ZERO;
    let mut b = Board::new(1);
    let _ = b.admit(Operation::Start, &name("a"), "ka", false);
    b.finish(1, Outcome::Success, t0);
    b.expire(t0 + Duration::from_secs(29), Duration::from_secs(30));
    assert_eq!(b.outcomes().len(), 1);
    b.expire(t0 + Duration::from_secs(30), Duration::from_secs(30));
    assert!(b.outcomes().is_empty());
    let mut s = snap(1, Readiness::Ready);
    s.revision = Revision(5);
    let mut t = Tracker::new(JobHandle {
        epoch: 1,
        serial: 1,
    });
    assert_eq!(t.observe(&s), Seen::Unknown(Unknown::Expired));
}

/// `jobs_invalidate`: progress, a cancellation request and a record's expiry advance the
/// revision although no row changed.
#[test]
fn ga4_jobs_invalidate_the_revision_without_a_row_changing() {
    let t0 = Duration::ZERO;
    let mut revisions = Revisions::new();
    let mut b = Board::new(1);
    let rows = vec![row("work")];
    let take = |revisions: &mut Revisions, b: &Board| {
        let mut s = snap(1, Readiness::Ready);
        s.rows = rows.clone();
        s.jobs = b.views();
        s.finished = b.outcomes();
        revisions.observe(s).revision
    };
    let r0 = take(&mut revisions, &b);
    assert_eq!(take(&mut revisions, &b), r0, "nothing changed");
    let _ = b.admit(Operation::Create, &name("rust"), "k", true);
    let r1 = take(&mut revisions, &b);
    assert!(r1 > r0, "admission");
    b.progress(1, "Downloading", "layer 1");
    let r2 = take(&mut revisions, &b);
    assert!(r2 > r1, "progress");
    b.request_cancel(1).expect("cancel");
    let r3 = take(&mut revisions, &b);
    assert!(r3 > r2, "cancellation request");
    b.finish(1, Outcome::Cancelled, t0);
    let r4 = take(&mut revisions, &b);
    assert!(r4 > r3, "cancellation");
    b.expire(t0 + Duration::from_secs(60), Duration::from_secs(30));
    let r5 = take(&mut revisions, &b);
    assert!(r5 > r4, "record expiry");
    assert_eq!(take(&mut revisions, &b), r5);
}

#[test]
fn a_client_drops_a_stale_snapshot_rereads_on_a_gap_and_forgets_an_owner_that_left() {
    let mut view = View::new();
    let mut s = snap(1, Readiness::Ready);
    s.revision = Revision(5);
    assert!(view.changed(Revision(5)), "nothing held yet");
    assert!(view.apply(s.clone()));
    assert!(!view.changed(Revision(5)));
    assert!(!view.changed(Revision(4)));
    assert!(view.changed(Revision(9)), "a gap is a reread");
    let mut old = s.clone();
    old.revision = Revision(4);
    assert!(!view.apply(old), "stale");
    assert_eq!(view.held().map(|h| h.revision), Some(Revision(5)));
    // A new owner restarts its numbers: its revision 1 is not stale.
    let mut next = snap(2, Readiness::Starting);
    next.revision = Revision(1);
    assert!(view.apply(next));
    view.owner_changed();
    assert!(view.held().is_none());
}

#[test]
fn a_tracker_names_the_job_by_owner_and_serial() {
    let handle = JobHandle {
        epoch: 1,
        serial: 2,
    };
    let mut t = Tracker::new(handle);
    let mut s = snap(1, Readiness::Ready);
    s.revision = Revision(4);
    s.finished.push(Finished {
        serial: 2,
        operation: Operation::Start,
        target: name("work"),
        outcome: Outcome::Success,
    });
    assert_eq!(t.observe(&s), Seen::Done(Outcome::Success));
    let mut stale = s.clone();
    stale.revision = Revision(3);
    assert_eq!(t.observe(&stale), Seen::Stale);
    // The same serial from another owner is not this job.
    let mut other = s.clone();
    other.epoch = 2;
    assert_eq!(t.observe(&other), Seen::Unknown(Unknown::OwnerChanged));
}
