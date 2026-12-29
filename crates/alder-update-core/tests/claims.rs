//! Claims U1 to U6 of docs/verification.md again, now through the driver, the ports' fake and the
//! record on a `MemFs`: any call can fail, and the power can go during any of them. None is
//! proved. The kernel's own tests carry the mutants.

use alder_domain::ImageDigest;
use alder_fileops::{FsError, MemFs, Path};
use alder_update_core::{
    Call, Command, Conditions, Driver, Event, FakeSystem, Fault, Health, Input, PortError,
    RecordFile, Signature, State, Step, from_kernel,
};
use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

const RECORD: &str = "/var/lib/alder/update/record.json";

fn d(n: u8) -> ImageDigest {
    ImageDigest::parse(&format!("sha256:{}", format!("{n:02x}").repeat(32))).expect("a digest")
}

fn record_file() -> RecordFile<MemFs> {
    let fs = MemFs::build()
        .folder("/var/lib/alder/update")
        .finish()
        .expect("the fixture");
    RecordFile::new(fs, Path::parse(RECORD).expect("the path"))
}

const GOOD: Conditions = Conditions {
    offline: false,
    metered: false,
    battery: None,
};

#[derive(Clone, Copy, Debug)]
enum Op {
    Tick(bool),
    Look,
    Run,
    Publish(u8),
    RollBack,
    Ask(u8),
    Unsigned(u8),
    Policy(bool),
    Break(Fault),
    /// The record's disk fails after this many effects.
    Disk(u32),
    Restart(bool),
    Booted,
    SignInEnded(bool),
    SessionConfirmed,
}

fn arb_fault() -> impl Strategy<Value = Fault> {
    prop_oneof![
        Just(Fault::Fail(PortError::Interrupted)),
        Just(Fault::Fail(PortError::Refused)),
        Just(Fault::PowerLost),
        Just(Fault::PowerLostAfter),
    ]
}

fn arb_op() -> impl Strategy<Value = Op> {
    prop_oneof![
        6 => prop::bool::weighted(0.1).prop_map(Op::Tick),
        1 => Just(Op::Look),
        24 => Just(Op::Run),
        3 => (0u8..4).prop_map(Op::Publish),
        3 => Just(Op::RollBack),
        1 => (0u8..4).prop_map(Op::Ask),
        1 => (0u8..4).prop_map(Op::Unsigned),
        1 => prop::bool::weighted(0.7).prop_map(Op::Policy),
        2 => arb_fault().prop_map(Op::Break),
        1 => (0u32..4).prop_map(Op::Disk),
        3 => any::<bool>().prop_map(Op::Restart),
        3 => Just(Op::Booted),
        4 => any::<bool>().prop_map(Op::SignInEnded),
        4 => Just(Op::SessionConfirmed),
    ]
}

/// What the properties remember besides the world.
#[derive(Default)]
struct Seen {
    /// Calls already judged.
    judged: usize,
    /// Verified since the last start.
    verified: Vec<ImageDigest>,
    /// Rolled back from, and not asked for since.
    left: Vec<ImageDigest>,
    announced: Vec<ImageDigest>,
    rolled_back_notices: Vec<ImageDigest>,
    ran: Vec<ImageDigest>,
    confirmed: Vec<ImageDigest>,
}

struct Run {
    driver: Driver<FakeSystem, MemFs>,
    seen: Seen,
    tape: Vec<Option<Step>>,
}

impl Run {
    fn new() -> Self {
        let (driver, _) =
            Driver::start(FakeSystem::new(d(0), d(1)), record_file()).expect("a start");
        let seen = Seen {
            ran: vec![d(0)],
            confirmed: vec![d(0)],
            ..Seen::default()
        };
        Self {
            driver,
            seen,
            tape: Vec::new(),
        }
    }

    fn judge(&mut self) -> Result<(), TestCaseError> {
        let system = self.driver.ports_mut().clone();
        let seen = &mut self.seen;
        for call in system.calls.iter().skip(seen.judged) {
            match call {
                Call::Verify(x) => seen.verified.push(x.clone()),
                Call::Fetch(x) => {
                    prop_assert!(!seen.left.contains(x), "U4: fetched {x} again");
                }
                Call::Stage(x) => {
                    prop_assert!(seen.verified.contains(x), "U1: staged unverified {x}");
                    prop_assert!(
                        seen.confirmed.contains(&system.status.booted.digest),
                        "U2: staged {x} while booted {} is on trial",
                        system.status.booted.digest
                    );
                    prop_assert!(!seen.left.contains(x), "U4: staged {x} again");
                }
                Call::RollBack => {
                    prop_assert!(
                        system.status.rollback_queued,
                        "U2: a second rollback took the first back"
                    );
                }
                Call::Announced(x) => {
                    prop_assert!(!seen.announced.contains(x), "U5: {x} announced twice");
                    seen.announced.push(x.clone());
                }
                Call::RolledBackNotice(x) => {
                    prop_assert!(
                        seen.confirmed.contains(&system.status.booted.digest),
                        "U5: rollback notice for {x} before confirmed session"
                    );
                    prop_assert!(
                        &system.status.booted.digest != x,
                        "U5: rollback notice while still booted on {x}"
                    );
                    seen.rolled_back_notices.push(x.clone());
                }
            }
        }
        seen.judged = system.calls.len();
        Ok(())
    }

    fn restart(&mut self, orderly: bool) -> Result<(), TestCaseError> {
        let orderly = orderly && !self.driver.ports_mut().dead;
        let empty = Driver::start(FakeSystem::new(d(0), d(0)), record_file())
            .expect("a start")
            .0;
        let (mut system, mut file) = std::mem::replace(&mut self.driver, empty).into_parts();
        let was = system.status.booted.digest.clone();
        system.boot(orderly);
        // U2: what ran before this start is still on disk, and at least one deployment is confirmed.
        let kept = system.status.rollback.as_ref().map(|r| r.digest.clone());
        prop_assert!(
            system.status.booted.digest == was || kept.as_ref() == Some(&was),
            "U2: {was} is gone"
        );
        if let Some(ref kept) = kept {
            prop_assert!(self.seen.ran.contains(kept), "U2: {kept} never ran");
        }
        let has_confirmed = self.seen.confirmed.contains(&system.status.booted.digest)
            || kept
                .as_ref()
                .is_some_and(|k| self.seen.confirmed.contains(k));
        prop_assert!(has_confirmed, "U2: no confirmed deployment remains");
        self.seen.ran.push(system.status.booted.digest.clone());
        self.seen.verified.clear();
        file.tree_mut().clear_fault();
        let (driver, _) = Driver::start(system, file).expect("the record reads");
        self.driver = driver;
        self.tape.push(None);
        Ok(())
    }

    fn apply(&mut self, op: Op) -> Result<(), TestCaseError> {
        let step = match op {
            Op::Tick(metered) => self
                .driver
                .send(Input::Tick(Conditions { metered, ..GOOD })),
            Op::Look => self.driver.send(Input::Look),
            Op::Run => self.driver.run_one(),
            Op::RollBack => self.driver.send(Input::RollBack),
            Op::Ask(n) => {
                self.seen.left.retain(|x| *x != d(n));
                self.driver.send(Input::Ask(d(n)))
            }
            Op::Publish(n) => {
                self.driver.ports_mut().newest = d(n);
                return Ok(());
            }
            Op::Unsigned(n) => {
                self.driver.ports_mut().unsigned = vec![d(n)];
                return Ok(());
            }
            Op::Policy(on) => {
                self.driver.ports_mut().status.signature = if on {
                    Signature::ContainerPolicy
                } else {
                    Signature::Insecure
                };
                return Ok(());
            }
            Op::Break(fault) => {
                self.driver.ports_mut().fault = Some(fault);
                return Ok(());
            }
            Op::Disk(after) => {
                let (system, mut file) = self.take();
                file.tree_mut().fail_after(after, FsError::Interrupted);
                // Restarting on the same parts keeps the fault in the tree.
                return match Driver::start(system, file) {
                    Ok((driver, _)) => {
                        self.driver = driver;
                        self.seen.verified.clear();
                        self.tape.push(None);
                        Ok(())
                    }
                    Err(e) => Err(TestCaseError::fail(format!("the record reads: {e}"))),
                };
            }
            Op::Restart(orderly) => return self.restart(orderly),
            Op::Booted => {
                let booted = self.driver.ports().status.booted.digest.clone();
                self.driver.send(Input::Booted(booted))
            }
            Op::SignInEnded(confirmed) => {
                let booted = self.driver.ports().status.booted.digest.clone();
                if confirmed && !self.seen.confirmed.contains(&booted) {
                    self.seen.confirmed.push(booted.clone());
                }
                self.driver.send(Input::SignInEnded {
                    image: booted,
                    confirmed,
                })
            }
            Op::SessionConfirmed => {
                let booted = self.driver.ports().status.booted.digest.clone();
                if !self.seen.confirmed.contains(&booted) {
                    self.seen.confirmed.push(booted.clone());
                }
                self.driver.send(Input::SessionConfirmed(booted))
            }
        };
        // A save that failed is reported, and its command is not carried out.
        if let Ok(Some(step)) = step {
            if matches!(step.event, Event::Interrupted) {
                prop_assert_eq!(step.command, None, "U3: a command after an interruption");
            }
            // Rolled back from as of the command: asking for the image afterwards counts.
            if step.command == Some(Command::RollBack) {
                let booted = self.driver.ports_mut().status.booted.digest.clone();
                self.seen.left.push(booted);
            }
            self.tape.push(Some(step));
        }
        self.judge()?;
        if self.driver.ports_mut().dead {
            self.restart(false)?;
        }
        Ok(())
    }

    fn take(&mut self) -> (FakeSystem, RecordFile<MemFs>) {
        let empty = Driver::start(FakeSystem::new(d(0), d(0)), record_file())
            .expect("a start")
            .0;
        std::mem::replace(&mut self.driver, empty).into_parts()
    }
}

fn run(ops: &[Op]) -> Result<Run, TestCaseError> {
    let mut run = Run::new();
    for op in ops {
        run.apply(*op)?;
    }
    Ok(run)
}

fn arb_ops() -> impl Strategy<Value = Vec<Op>> {
    prop::collection::vec(arb_op(), 0..150)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]
    #[test]
    fn u1_to_u6_hold_over_the_fakes(ops in arb_ops()) {
        run(&ops)?;
    }

    /// The tape of a run, faults and restarts included, replays to the same commands.
    #[test]
    fn a_tape_of_the_driver_replays(ops in prop::collection::vec(arb_op(), 0..150)) {
        // A failed save leaves its step off the tape, so the disk stays healthy here.
        let ops: Vec<Op> = ops.into_iter().filter(|op| !matches!(op, Op::Disk(_))).collect();
        let tape = run(&ops)?.tape;
        let mut state = State::default();
        for entry in tape {
            match entry {
                Some(Step { event, command }) => {
                    let (next, again) = alder_update_kernel::step(state, event);
                    prop_assert_eq!(again, command);
                    state = next;
                }
                None => state = State::resume(state.record().clone()),
            }
        }
    }
}

fn driver_on_a() -> Driver<FakeSystem, MemFs> {
    Driver::start(FakeSystem::new(d(0), d(1)), record_file())
        .expect("a start")
        .0
}

fn check(driver: &mut Driver<FakeSystem, MemFs>) {
    driver.send(Input::Tick(GOOD)).expect("sent");
    driver.run().expect("run");
}

/// The A → B → A walk, then C, over the fakes.
#[test]
fn a_to_b_to_a_and_then_c() {
    let mut driver = driver_on_a();
    check(&mut driver);
    assert_eq!(
        driver.ports_mut().calls,
        [
            Call::Fetch(d(1)),
            Call::Verify(d(1)),
            Call::Stage(d(1)),
            Call::Announced(d(1))
        ]
    );

    let (mut system, file) = driver.into_parts();
    system.boot(true);
    let (mut driver, _) = Driver::start(system, file).expect("a start");
    driver.send(Input::RollBack).expect("sent");
    driver.run().expect("run");
    assert!(driver.ports_mut().status.rollback_queued);

    let (mut system, file) = driver.into_parts();
    system.boot(true);
    system.calls.clear();
    let (mut driver, _) = Driver::start(system, file).expect("a start");
    check(&mut driver);
    assert_eq!(driver.ports_mut().status.booted.digest, d(0));
    assert_eq!(driver.ports_mut().calls, []);

    driver.ports_mut().newest = d(2);
    check(&mut driver);
    assert_eq!(driver.ports_mut().calls.len(), 4);
}

#[test]
fn an_unsigned_image_is_not_staged() {
    let mut driver = driver_on_a();
    driver.ports_mut().unsigned = vec![d(1)];
    check(&mut driver);
    assert_eq!(driver.ports_mut().calls, [Call::Fetch(d(1))]);
}

/// The command of a step whose record could not be saved is not carried out.
#[test]
fn nothing_is_carried_out_before_the_record_is_saved() {
    let mut driver = driver_on_a();
    driver.send(Input::RollBack).expect("sent");
    driver.ports_mut().status.rollback = Some(alder_update_core::Deployment {
        digest: d(9),
        version: None,
    });
    let (system, mut file) = driver.into_parts();
    file.tree_mut().fail_after(0, FsError::Interrupted);
    let (mut driver, _) = Driver::start(system, file).expect("a start");
    driver.send(Input::RollBack).expect("sent");
    assert!(driver.run().is_err());
    assert_eq!(driver.ports_mut().calls, []);
    assert_eq!(driver.next_command(), None);
    assert!(!driver.ports_mut().status.rollback_queued);
}

#[test]
fn a_kernel_digest_reads_back() {
    let d = d(171);
    assert_eq!(
        alder_update_core::to_kernel(&d).and_then(from_kernel),
        Some(d)
    );
}

/// A `bootc rollback` that fails frees the machine: it can be asked again.
#[test]
fn a_failed_rollback_can_be_asked_again() {
    for error in [PortError::Refused, PortError::Interrupted] {
        let mut driver = driver_on_a();
        driver.ports_mut().status.rollback = Some(alder_update_core::Deployment {
            digest: d(9),
            version: None,
        });
        driver.send(Input::RollBack).expect("sent");
        driver.run_one().expect("read");
        driver.ports_mut().fault = Some(Fault::Fail(error));
        driver.run_one().expect("failed");
        assert!(!driver.ports_mut().status.rollback_queued);
        driver.send(Input::RollBack).expect("sent");
        driver.run().expect("run");
        assert!(driver.ports_mut().status.rollback_queued, "{error}");
    }
}

/// End-to-end boot-health flow through Driver + FakeSystem + RecordFile (#1503):
/// A (confirmed) -> stage B -> reboot into B (OnTrial) -> C blocked while on trial ->
/// two failed sign-ins trigger automatic rollback -> reboot into A (Confirmed) ->
/// one rollback notification on first confirmed session -> B blocked, C staged.
#[test]
fn boot_health_trial_auto_rollback_and_single_notice_over_fakes() {
    let mut driver = driver_on_a();
    check(&mut driver);
    assert_eq!(
        driver.ports().status.staged.as_ref().map(|s| &s.digest),
        Some(&d(1))
    );

    // Reboot into B: enters OnTrial(B, 0).
    let (mut system, file) = driver.into_parts();
    system.boot(true);
    system.newest = d(2);
    system.calls.clear();
    let (mut driver, _) = Driver::start(system, file).expect("start on B");
    driver.send(Input::Booted(d(1))).expect("booted B");
    driver.run().expect("run");
    assert!(matches!(
        driver.state().health(),
        Some(Health::OnTrial(_, 0))
    ));

    // U2 sharpened: C must NOT be staged while B is on trial.
    check(&mut driver);
    assert_eq!(driver.ports().calls, []);

    // First failed sign-in, then reboot into B: stays OnTrial(B, 1).
    driver
        .send(Input::SignInEnded {
            image: d(1),
            confirmed: false,
        })
        .expect("sign in 1");
    driver.run().expect("run");
    let (mut system, file) = driver.into_parts();
    system.boot(true);
    let (mut driver, _) = Driver::start(system, file).expect("second boot on B");
    driver.send(Input::Booted(d(1))).expect("booted B again");
    driver.run().expect("run");
    assert!(matches!(
        driver.state().health(),
        Some(Health::OnTrial(_, 1))
    ));

    // Second failed sign-in triggers automatic rollback (U11).
    driver
        .send(Input::SignInEnded {
            image: d(1),
            confirmed: false,
        })
        .expect("sign in 2");
    driver.run().expect("run");
    assert!(driver.ports().status.rollback_queued);

    // Reboot into A: A is already Confirmed, and first confirmed session raises one notice (U5).
    let (mut system, file) = driver.into_parts();
    system.boot(true);
    system.calls.clear();
    let (mut driver, _) = Driver::start(system, file).expect("back on A");
    driver.send(Input::Booted(d(0))).expect("booted A");
    driver.run().expect("run");
    assert!(matches!(
        driver.state().health(),
        Some(Health::Confirmed(_))
    ));
    assert_eq!(driver.ports().calls, []);

    driver
        .send(Input::SessionConfirmed(d(0)))
        .expect("confirmed A");
    driver.run().expect("run");
    assert_eq!(driver.ports().calls, [Call::RolledBackNotice(d(1))]);

    // Second confirmation does not duplicate the notice (U5).
    driver
        .send(Input::SessionConfirmed(d(0)))
        .expect("confirmed A again");
    driver.run().expect("run");
    assert_eq!(driver.ports().calls, [Call::RolledBackNotice(d(1))]);

    // U12: failed sign-ins on confirmed A never trigger automatic rollback.
    for _ in 0..3 {
        driver
            .send(Input::SignInEnded {
                image: d(0),
                confirmed: false,
            })
            .expect("sign in failed on A");
        driver.run().expect("run");
    }
    assert!(!driver.ports().status.rollback_queued);

    // U4 widened: B is not re-offered, while C IS staged.
    driver.ports_mut().calls.clear();
    driver.ports_mut().newest = d(1);
    check(&mut driver);
    assert_eq!(driver.ports().calls, []);

    driver.ports_mut().newest = d(2);
    check(&mut driver);
    assert_eq!(
        driver.ports().calls,
        [
            Call::Fetch(d(2)),
            Call::Verify(d(2)),
            Call::Stage(d(2)),
            Call::Announced(d(2)),
        ]
    );
}
