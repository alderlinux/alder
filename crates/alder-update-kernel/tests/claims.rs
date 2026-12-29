//! Claims U1 to U6, U11, and U12 of docs/verification.md, property-tested, each with a mutant the
//! property must fail. None is proved.
//!
//! The machine runs against a fake of the system: the deployments, the registry, a person, and a
//! driver that carries out one command at a time and can fail or lose power between any two.

use std::collections::VecDeque;

use alder_update_kernel::{
    Command, Conditions, Digest, Event, Health, MAX_FAILED_SIGN_INS, Phase, Record, State, Status,
    step, welcome,
};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, TestCaseError, TestError, TestRng, TestRunner};

type Step = fn(State, Event) -> (State, Option<Command>);

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

const GOOD: Conditions = Conditions {
    offline: false,
    metered: false,
    battery: None,
};

/// What can happen to the world.
#[derive(Clone, Copy, Debug)]
enum Op {
    Tick(Conditions),
    /// The command at the head of the queue is carried out and answered.
    Deliver,
    /// It is not carried out; the machine hears that it stopped.
    Fail(bool),
    /// Power goes before the command is carried out.
    PowerLoss,
    /// The command is carried out and power goes before the answer is heard.
    PowerLossAfter,
    /// An orderly restart, which also lets a staged image take over.
    Restart,
    Publish(u8),
    RollBackRequested,
    /// `bootc rollback` typed by a person, past the machine.
    ExternalRollback,
    Asked(u8),
    /// Someone reads the deployments unprompted.
    Look,
    /// A late or repeated answer.
    Stray(u8, u8),
    PolicyOff(bool),
    /// Early boot reports the currently booted deployment.
    Booted,
    /// A sign-in on the currently booted deployment ended (`true` = confirmed, `false` = failed).
    SignInEnded(bool),
    /// The session on the currently booted deployment stayed up for 60s and confirmed.
    SessionConfirmed,
}

fn arb_conditions() -> impl Strategy<Value = Conditions> {
    prop_oneof![
        6 => Just(GOOD),
        1 => (any::<bool>(), any::<bool>(), prop::option::of(0u8..=100))
            .prop_map(|(offline, metered, battery)| Conditions { offline, metered, battery }),
    ]
}

fn arb_op() -> impl Strategy<Value = Op> {
    prop_oneof![
        6 => arb_conditions().prop_map(Op::Tick),
        24 => Just(Op::Deliver),
        1 => any::<bool>().prop_map(Op::Fail),
        1 => Just(Op::PowerLoss),
        1 => Just(Op::PowerLossAfter),
        3 => Just(Op::Restart),
        3 => (0u8..4).prop_map(Op::Publish),
        2 => Just(Op::RollBackRequested),
        1 => Just(Op::ExternalRollback),
        1 => (0u8..4).prop_map(Op::Asked),
        1 => Just(Op::Look),
        1 => (0u8..3, 0u8..4).prop_map(|(k, n)| Op::Stray(k, n)),
        1 => prop::bool::weighted(0.3).prop_map(Op::PolicyOff),
        3 => Just(Op::Booted),
        4 => any::<bool>().prop_map(Op::SignInEnded),
        4 => Just(Op::SessionConfirmed),
    ]
}

fn arb_ops() -> impl Strategy<Value = Vec<Op>> {
    prop::collection::vec(arb_op(), 0..140)
}

struct World {
    step: Step,
    state: State,
    /// The persisted record: written before a command is carried out.
    disk: Record,
    queue: VecDeque<Command>,
    system: Status,
    published: Digest,
    /// Every deployment that has been the running one.
    ran: Vec<Digest>,
    /// Deployments that have reached a confirmed session (initial booted image starts confirmed).
    confirmed: Vec<Digest>,
    /// Images the machine was told were rolled back from, and not asked for since.
    left: Vec<Digest>,
    notified: Vec<Digest>,
    /// Automatic rollbacks awaiting their one-shot post-rollback notification (U5).
    pending_auto_notices: Vec<Digest>,
    /// Whether the person has an unanswered `RollBackRequested` in the current boot.
    user_rollback_pending: bool,
    /// Verified since the last start.
    verified: Vec<Digest>,
    tape: Vec<(Option<Event>, Option<Command>)>,
}

impl World {
    fn new(step: Step) -> Self {
        Self {
            step,
            state: State::default(),
            disk: Record::default(),
            queue: VecDeque::new(),
            system: Status {
                booted: d(0),
                staged: None,
                rollback: None,
                rollback_queued: false,
                policy_enforced: true,
            },
            published: d(1),
            ran: vec![d(0)],
            confirmed: vec![d(0)],
            left: Vec::new(),
            notified: Vec::new(),
            pending_auto_notices: Vec::new(),
            user_rollback_pending: false,
            verified: Vec::new(),
            tape: Vec::new(),
        }
    }

    fn feed(&mut self, event: Event) -> Result<(), TestCaseError> {
        match event {
            Event::Verified(x) => self.verified.push(x),
            Event::Asked(x) => self.left.retain(|l| *l != x),
            Event::Status(s) if s.rollback_queued => self.leave(s.booted),
            Event::SessionConfirmed(x) | Event::SignInEnded(x, true) if x == self.system.booted => {
                if !self.confirmed.contains(&x) {
                    self.confirmed.push(x);
                }
                self.pending_auto_notices.retain(|b| *b != x);
            }
            Event::RollBackRequested => {
                if !matches!(self.state.phase(), Phase::RollingBack(_)) {
                    self.user_rollback_pending = true;
                }
            }
            Event::RollBackFailed | Event::Interrupted | Event::Refused => {
                if matches!(event, Event::RollBackFailed) {
                    self.pending_auto_notices
                        .retain(|b| *b != self.system.booted);
                }
                self.user_rollback_pending = false;
            }
            _ => {}
        }
        let before = self.state.clone();
        let (state, command) = (self.step)(before.clone(), event);
        self.state = state;
        self.disk = self.state.record().clone();
        self.tape.push((Some(event), command));
        // U3: an interruption asks for nothing and touches no record.
        if matches!(event, Event::Interrupted)
            && matches!(before.phase(), Phase::Downloading(_) | Phase::Verifying(_))
        {
            prop_assert_eq!(command, None, "U3: a command after an interruption");
            prop_assert_eq!(before.record(), self.state.record(), "U3: record changed");
        }
        if let Some(command) = command {
            self.check(event, command)?;
            self.queue.push_back(command);
        } else if matches!(event, Event::Status(_)) && before.phase() == Phase::AskedToRollBack {
            // The user's rollback request was answered with no command (e.g. no rollback slot).
            self.user_rollback_pending = false;
        }
        Ok(())
    }

    fn leave(&mut self, x: Digest) {
        if !self.left.contains(&x) {
            self.left.push(x);
        }
    }

    fn check(&mut self, event: Event, command: Command) -> Result<(), TestCaseError> {
        match command {
            Command::Stage(x) => {
                prop_assert!(self.verified.contains(&x), "U1: staged unverified {x:?}");
                prop_assert!(
                    self.confirmed.contains(&self.system.booted),
                    "U2: staged {x:?} while booted {:?} is on trial",
                    self.system.booted
                );
                prop_assert!(!self.left.contains(&x), "U4: staged {x:?} again");
            }
            Command::Fetch(x) => {
                prop_assert!(!self.left.contains(&x), "U4: fetched {x:?} again");
            }
            Command::Notify(x) => {
                prop_assert!(!self.notified.contains(&x), "U5: {x:?} announced twice");
                self.notified.push(x);
            }
            Command::NotifyRolledBack(x) => {
                prop_assert!(
                    self.confirmed.contains(&self.system.booted),
                    "U5: rollback notice for {x:?} raised before confirmed session"
                );
                prop_assert!(
                    self.system.booted != x,
                    "U5: rollback notice for {x:?} raised while still booted on {x:?}"
                );
                prop_assert!(
                    self.pending_auto_notices.contains(&x),
                    "U5: unexpected or duplicate automatic rollback notice for {x:?}"
                );
                self.pending_auto_notices.retain(|b| *b != x);
            }
            Command::RollBack => {
                let user_requested = self.user_rollback_pending;
                self.user_rollback_pending = false;
                if user_requested {
                    prop_assert!(
                        matches!(event, Event::Status(s) if !s.rollback_queued),
                        "U2: U12: a rollback out of {event:?}"
                    );
                } else {
                    // Automatic rollback (U12): never away from a confirmed deployment, and never
                    // undoing a queued rollback.
                    prop_assert!(
                        !self.confirmed.contains(&self.system.booted),
                        "U12: automatic rollback away from confirmed {:?}",
                        self.system.booted
                    );
                    prop_assert!(
                        matches!(event, Event::Status(s) if !s.rollback_queued),
                        "U2: U12: automatic rollback out of {event:?}"
                    );
                    if !self.pending_auto_notices.contains(&self.system.booted) {
                        self.pending_auto_notices.push(self.system.booted);
                    }
                }
                self.leave(self.system.booted);
            }
            Command::ReadStatus | Command::QueryRegistry | Command::Verify(_) => {}
        }
        Ok(())
    }

    /// The effect of a command on the system, and its answer.
    fn carry_out(&mut self, command: Command) -> Result<Option<Event>, TestCaseError> {
        Ok(match command {
            Command::ReadStatus => Some(Event::Status(self.system)),
            Command::QueryRegistry => Some(Event::Published(self.published)),
            Command::Fetch(x) => Some(Event::Fetched(x)),
            Command::Verify(x) => Some(Event::Verified(x)),
            Command::Stage(x) => {
                // `bootc upgrade` over a queued rollback replaces the order the person asked for.
                prop_assert!(
                    !self.system.rollback_queued,
                    "U2: staged over a queued rollback"
                );
                let kept = (self.system.booted, self.system.rollback);
                self.system.staged = Some(x);
                prop_assert_eq!(kept, (self.system.booted, self.system.rollback));
                Some(Event::Staged(x))
            }
            Command::Notify(_) | Command::NotifyRolledBack(_) => None,
            Command::RollBack => {
                prop_assert!(
                    !self.system.rollback_queued,
                    "U2: U12: a second rollback takes the first back"
                );
                self.roll_back();
                Some(Event::RollBackQueued)
            }
        })
    }

    /// `bootc rollback`: reorders the two deployments at the next restart and drops a staged one.
    /// Run twice, it takes the request back.
    fn roll_back(&mut self) {
        if self.system.rollback.is_some() {
            self.system.rollback_queued = !self.system.rollback_queued;
            self.system.staged = None;
        }
    }

    /// The machine starts again. A staged image takes over only after an orderly shutdown.
    fn boot(&mut self, orderly: bool) -> Result<(), TestCaseError> {
        let was = self.system.booted;
        if self.system.rollback_queued {
            if let Some(previous) = self.system.rollback {
                self.system.booted = previous;
                self.system.rollback = Some(was);
            }
        } else if orderly && let Some(next) = self.system.staged {
            self.system.booted = next;
            self.system.rollback = Some(was);
        }
        self.system.staged = None;
        self.system.rollback_queued = false;
        // U2 (sharpened): what ran before this start is still on disk, and at least one of
        // {booted, rollback} is a confirmed deployment (so a trial image always keeps a confirmed
        // deployment in the rollback slot).
        let held = [Some(self.system.booted), self.system.rollback];
        prop_assert!(held.contains(&Some(was)), "U2: {was:?} is gone");
        if let Some(kept) = self.system.rollback {
            prop_assert!(self.ran.contains(&kept), "U2: {kept:?} never ran");
        }
        let has_confirmed = self.confirmed.contains(&self.system.booted)
            || self
                .system
                .rollback
                .is_some_and(|kept| self.confirmed.contains(&kept));
        prop_assert!(
            has_confirmed,
            "U2: neither booted {:?} nor rollback {:?} is confirmed",
            self.system.booted,
            self.system.rollback
        );
        self.ran.push(self.system.booted);
        self.queue.clear();
        self.verified.clear();
        self.user_rollback_pending = false;
        self.state = State::resume(self.disk.clone());
        self.tape.push((None, None));
        Ok(())
    }

    fn apply(&mut self, op: Op) -> Result<(), TestCaseError> {
        match op {
            Op::Tick(c) => self.feed(Event::Tick(c))?,
            Op::Deliver => {
                if let Some(command) = self.queue.pop_front()
                    && let Some(answer) = self.carry_out(command)?
                {
                    self.feed(answer)?;
                }
            }
            Op::Fail(refused) => {
                if let Some(command) = self.queue.pop_front() {
                    self.feed(match command {
                        Command::RollBack => Event::RollBackFailed,
                        _ if refused => Event::Refused,
                        _ => Event::Interrupted,
                    })?;
                }
            }
            Op::PowerLoss => self.boot(false)?,
            Op::PowerLossAfter => {
                if let Some(command) = self.queue.pop_front() {
                    self.carry_out(command)?;
                }
                self.boot(false)?;
            }
            Op::Restart => self.boot(true)?,
            Op::Publish(n) => self.published = d(n),
            Op::RollBackRequested => self.feed(Event::RollBackRequested)?,
            Op::ExternalRollback => {
                // Assumed: nobody else moves the deployments while the machine is about to.
                let racing = self
                    .queue
                    .iter()
                    .any(|c| matches!(c, Command::Stage(_) | Command::RollBack));
                if !racing {
                    self.roll_back();
                }
            }
            Op::Asked(n) => self.feed(Event::Asked(d(n)))?,
            Op::Look => self.feed(Event::Status(self.system))?,
            Op::Stray(kind, n) => {
                // `Verified` is the driver's word for a signature it checked: a repeat is only
                // possible for one it did check. `Staged` likewise.
                match kind {
                    0 => self.feed(Event::Fetched(d(n)))?,
                    1 if self.verified.contains(&d(n)) => self.feed(Event::Verified(d(n)))?,
                    2 if self.system.staged == Some(d(n)) => self.feed(Event::Staged(d(n)))?,
                    _ => {}
                }
            }
            Op::PolicyOff(off) => self.system.policy_enforced = !off,
            Op::Booted => self.feed(Event::Booted(self.system.booted))?,
            Op::SignInEnded(confirmed) => {
                self.feed(Event::SignInEnded(self.system.booted, confirmed))?;
            }
            Op::SessionConfirmed => self.feed(Event::SessionConfirmed(self.system.booted))?,
        }
        Ok(())
    }
}

fn run(step: Step, ops: &[Op]) -> Result<World, TestCaseError> {
    let mut world = World::new(step);
    for op in ops {
        world.apply(*op)?;
    }
    Ok(world)
}

/// A runner that draws the same cases every time, so that a mutant is not caught by luck.
fn same_cases(cases: u32) -> TestRunner {
    TestRunner::new_with_rng(
        Config {
            cases,
            failure_persistence: None,
            ..Config::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    )
}

/// The mutant is caught by the claim's own message.
fn caught(mutant: Step, claim: &str) {
    let tag = format!("{claim}:");
    let result = same_cases(20_000).run(&arb_ops(), |ops| {
        match run(mutant, &ops) {
            // Another claim failing first is not this mutant being caught.
            Err(TestCaseError::Fail(why)) if why.message().contains(&tag) => {
                Err(TestCaseError::Fail(why))
            }
            _ => Ok(()),
        }
    });
    assert!(
        matches!(result, Err(TestError::Fail(..))),
        "the property did not catch the mutant of {claim}"
    );
}

/// Every claim that is checked along a run is checked in every run; these name them one by one.
fn holds(claim: &str) {
    let tag = format!("{claim}:");
    let mut runner = TestRunner::new(Config {
        cases: 2048,
        failure_persistence: None,
        ..Config::default()
    });
    let result = runner.run(&arb_ops(), |ops| match run(step, &ops) {
        Err(TestCaseError::Fail(why)) if why.message().contains(&tag) => {
            Err(TestCaseError::Fail(why))
        }
        _ => Ok(()),
    });
    assert!(result.is_ok(), "{result:?}");
}

proptest! {
    #![proptest_config(Config { cases: 4096, ..Config::default() })]
    #[test]
    fn the_machine_keeps_every_claim_in_the_fake(ops in arb_ops()) {
        run(step, &ops)?;
    }
}

#[test]
fn u1_verify_before_stage() {
    holds("U1");
}

#[test]
fn u1_the_property_catches_staging_what_was_only_fetched() {
    fn mutant(state: State, event: Event) -> (State, Option<Command>) {
        let (state, command) = step(state, event);
        match command {
            Some(Command::Verify(x)) => (state, Some(Command::Stage(x))),
            other => (state, other),
        }
    }
    caught(mutant, "U1");
}

#[test]
fn u2_known_good_retained() {
    holds("U2");
}

#[test]
fn u2_the_property_catches_a_machine_that_ignores_a_queued_rollback() {
    fn mutant(state: State, event: Event) -> (State, Option<Command>) {
        let event = match event {
            Event::Status(s) => Event::Status(Status {
                rollback_queued: false,
                ..s
            }),
            other => other,
        };
        step(state, event)
    }
    caught(mutant, "U2");
}

#[test]
fn u2_the_property_catches_staging_while_on_trial() {
    fn mutant(mut state: State, event: Event) -> (State, Option<Command>) {
        // Pretend an OnTrial deployment is already Confirmed right before reading Status.
        if let Some(Health::OnTrial(trial, _)) = state.health()
            && matches!(event, Event::Status(_))
        {
            state = step(state, Event::SessionConfirmed(trial)).0;
        }
        step(state, event)
    }
    caught(mutant, "U2");
}

#[test]
fn u3_interrupt_is_safe() {
    holds("U3");
}

#[test]
fn u3_the_property_catches_a_rollback_on_interruption() {
    fn mutant(state: State, event: Event) -> (State, Option<Command>) {
        let (state, command) = step(state, event);
        if event == Event::Interrupted {
            (state, Some(Command::RollBack))
        } else {
            (state, command)
        }
    }
    caught(mutant, "U3");
}

#[test]
fn u4_rollback_not_reoffered() {
    holds("U4");
}

#[test]
fn u4_the_property_catches_a_machine_that_forgets_rollbacks() {
    fn mutant(state: State, event: Event) -> (State, Option<Command>) {
        // Neither the record nor the previous system's place keeps an image from being offered.
        let event = match event {
            Event::Status(s) if state.phase() != Phase::AskedToRollBack => Event::Status(Status {
                rollback: None,
                ..s
            }),
            other => other,
        };
        let (state, command) = step(state, event);
        if matches!(event, Event::Tick(_)) && command.is_some() {
            let mut record = state.record().clone();
            record.rejected.clear();
            // Built again from the thinner record, then ticked again.
            return step(State::resume(record), event);
        }
        (state, command)
    }
    caught(mutant, "U4");
}

#[test]
fn u5_one_notification() {
    holds("U5");
}

#[test]
fn u5_the_property_catches_a_machine_that_forgets_what_it_announced() {
    fn mutant(state: State, event: Event) -> (State, Option<Command>) {
        let (state, command) = step(state, event);
        if matches!(event, Event::Tick(_)) && command.is_some() {
            let mut record = state.record().clone();
            record.notified.clear();
            return step(State::resume(record), event);
        }
        (state, command)
    }
    caught(mutant, "U5");
}

#[test]
fn u5_the_property_catches_duplicate_rollback_notification() {
    fn mutant(state: State, event: Event) -> (State, Option<Command>) {
        let pending = state.record().pending_rollback_notice;
        let (next, command) = step(state, event);
        if matches!(command, Some(Command::NotifyRolledBack(_)))
            && let Some(bad) = pending
        {
            let mut record = next.record().clone();
            record.pending_rollback_notice = Some(bad);
            return (State::resume(record), command);
        }
        (next, command)
    }
    caught(mutant, "U5");
}

/// Checks U11 (`trial_ends`): starting from `OnTrial(d, initial_failed)` with a previous
/// deployment available, arbitrary interleaved events plus two `SignInEnded(d, false)` always
/// reach `Confirmed(d)` or emit `Command::RollBack` after at most two unconfirmed sign-ins.
fn check_trial_ends(
    machine: Step,
    initial_failed: u8,
    interleaved: &[Event],
) -> Result<(), TestCaseError> {
    let (a, b) = (d(0), d(1));
    let on_b = Status {
        booted: b,
        staged: None,
        rollback: Some(a),
        rollback_queued: false,
        policy_enforced: true,
    };
    let mut state = State::resume(Record {
        health: Some(Health::OnTrial(b, initial_failed)),
        confirmed: vec![a],
        ..Record::default()
    });
    let mut rolled_back = false;
    let mut failed_sent = 0u8;

    let feed_and_deliver = |state: &mut State, event: Event, rolled_back: &mut bool| {
        let (next, cmd) = machine(std::mem::take(state), event);
        *state = next;
        let mut pending = cmd;
        for _ in 0..4 {
            let Some(c) = pending.take() else { break };
            match c {
                Command::ReadStatus => {
                    let (n, c2) = machine(std::mem::take(state), Event::Status(on_b));
                    *state = n;
                    pending = c2;
                }
                Command::RollBack => {
                    *rolled_back = true;
                    let (n, c2) = machine(std::mem::take(state), Event::RollBackQueued);
                    *state = n;
                    pending = c2;
                }
                Command::QueryRegistry => {
                    let (n, c2) = machine(std::mem::take(state), Event::Published(d(2)));
                    *state = n;
                    pending = c2;
                }
                Command::Fetch(x) => {
                    let (n, c2) = machine(std::mem::take(state), Event::Fetched(x));
                    *state = n;
                    pending = c2;
                }
                Command::Verify(x) => {
                    let (n, c2) = machine(std::mem::take(state), Event::Verified(x));
                    *state = n;
                    pending = c2;
                }
                Command::Stage(x) => {
                    let (n, c2) = machine(std::mem::take(state), Event::Staged(x));
                    *state = n;
                    pending = c2;
                }
                Command::Notify(_) | Command::NotifyRolledBack(_) => {}
            }
        }
    };

    for &ev in interleaved {
        // Keep the world on trial image B without external RollBackRequested so we test
        // automatic trial termination.
        let safe_ev = match ev {
            Event::Tick(c) => Event::Tick(c),
            Event::Booted(_) => Event::Booted(b),
            Event::Status(_) => Event::Status(on_b),
            Event::Interrupted => Event::Interrupted,
            Event::Refused => Event::Refused,
            Event::Published(x) => Event::Published(x),
            Event::SessionConfirmed(_) => Event::SessionConfirmed(b),
            Event::SignInEnded(_, true) => Event::SignInEnded(b, true),
            Event::SignInEnded(_, false) => {
                if failed_sent < MAX_FAILED_SIGN_INS {
                    failed_sent = failed_sent.saturating_add(1);
                    Event::SignInEnded(b, false)
                } else {
                    continue;
                }
            }
            _ => continue,
        };
        feed_and_deliver(&mut state, safe_ev, &mut rolled_back);
        if state.health() == Some(Health::Confirmed(b)) || rolled_back {
            return Ok(());
        }
    }

    // Complete up to 2 unconfirmed sign-ins on B.
    while failed_sent < MAX_FAILED_SIGN_INS {
        failed_sent = failed_sent.saturating_add(1);
        feed_and_deliver(&mut state, Event::SignInEnded(b, false), &mut rolled_back);
        if state.health() == Some(Health::Confirmed(b)) || rolled_back {
            return Ok(());
        }
    }

    // Even if initial_failed was already >= 2 and no SignInEnded ran yet, Booted(b) ends trial.
    if state.health() != Some(Health::Confirmed(b)) && !rolled_back {
        feed_and_deliver(&mut state, Event::Booted(b), &mut rolled_back);
    }

    prop_assert!(
        state.health() == Some(Health::Confirmed(b)) || rolled_back,
        "U11: trial image stayed on trial after {MAX_FAILED_SIGN_INS} failed sign-ins: {:?}, phase={:?}",
        state.health(),
        state.phase()
    );
    Ok(())
}

proptest! {
    #![proptest_config(Config { cases: 2048, ..Config::default() })]
    #[test]
    fn u11_trial_ends(
        initial_failed in 0u8..=3,
        interleaved in prop::collection::vec(arb_event(), 0..24),
    ) {
        check_trial_ends(step, initial_failed, &interleaved)?;
    }
}

#[test]
fn u11_the_property_catches_a_machine_that_never_counts_failed_sign_ins() {
    fn mutant(state: State, event: Event) -> (State, Option<Command>) {
        if matches!(event, Event::SignInEnded(_, false)) {
            return (state, None);
        }
        step(state, event)
    }
    let strat = (0u8..=1, prop::collection::vec(arb_event(), 0..16));
    let result = same_cases(2048).run(&strat, |(initial_failed, interleaved)| {
        check_trial_ends(mutant, initial_failed, &interleaved)
    });
    assert!(
        matches!(result, Err(TestError::Fail(..))),
        "U11 did not catch the mutant that never counts failed sign-ins"
    );
}

#[test]
fn u12_confirmed_is_kept() {
    holds("U12");
}

#[test]
fn u12_the_property_catches_auto_rollback_from_confirmed() {
    fn mutant(state: State, event: Event) -> (State, Option<Command>) {
        if let Event::SignInEnded(d, false) = event
            && matches!(state.health(), Some(Health::Confirmed(c)) if c == d)
        {
            return (state, Some(Command::RollBack));
        }
        step(state, event)
    }
    caught(mutant, "U12");
}

#[test]
fn u4_auto_rollback_is_not_reoffered() {
    let (a, b, c) = (d(0), d(1), d(2));
    let on_b = Status {
        booted: b,
        staged: None,
        rollback: Some(a),
        rollback_queued: false,
        policy_enforced: true,
    };
    let on_a = Status {
        booted: a,
        staged: None,
        rollback: Some(b),
        rollback_queued: false,
        policy_enforced: true,
    };
    // Start with A confirmed, boot B on trial.
    let mut state = State::resume(Record {
        health: Some(Health::Confirmed(a)),
        confirmed: vec![a],
        ..Record::default()
    });
    state = step(state, Event::Booted(b)).0;
    assert_eq!(state.health(), Some(Health::OnTrial(b, 0)));

    // Two failed sign-ins trigger automatic rollback.
    let (s, cmd) = step(state, Event::SignInEnded(b, false));
    assert_eq!(cmd, None);
    let (s, cmd) = step(s, Event::SignInEnded(b, false));
    assert_eq!(cmd, Some(Command::ReadStatus));
    let (s, cmd) = step(s, Event::Status(on_b));
    assert_eq!(cmd, Some(Command::RollBack));
    let (s, _) = step(s, Event::RollBackQueued);

    // Reboot into A: A is immediately Confirmed; first confirmed session announces rollback ONCE.
    let s = State::resume(s.record().clone());
    let (s, cmd) = step(s, Event::Booted(a));
    assert_eq!(cmd, None);
    assert_eq!(s.health(), Some(Health::Confirmed(a)));
    let (s, cmd) = step(s, Event::SessionConfirmed(a));
    assert_eq!(cmd, Some(Command::NotifyRolledBack(b)));
    let (s, cmd) = step(s, Event::SessionConfirmed(a));
    assert_eq!(cmd, None);

    // B is not offered again (U4), while C IS offered.
    let (s, _) = step(s, Event::Tick(GOOD));
    let (s, _) = step(s, Event::Status(on_a));
    let (s, cmd) = step(s, Event::Published(b));
    assert_eq!(cmd, None);
    let (s, _) = step(s, Event::Tick(GOOD));
    let (s, _) = step(s, Event::Status(on_a));
    let (_, cmd) = step(s, Event::Published(c));
    assert_eq!(cmd, Some(Command::Fetch(c)));
}

fn arb_digest() -> impl Strategy<Value = Digest> {
    (0u8..4).prop_map(d)
}

/// Any event at all, including answers nothing asked for and statuses no system would report.
fn arb_event() -> impl Strategy<Value = Event> {
    let status = (
        arb_digest(),
        prop::option::of(arb_digest()),
        prop::option::of(arb_digest()),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(
            |(booted, staged, rollback, rollback_queued, policy_enforced)| Status {
                booted,
                staged,
                rollback,
                rollback_queued,
                policy_enforced,
            },
        );
    prop_oneof![
        arb_conditions().prop_map(Event::Tick),
        status.prop_map(Event::Status),
        arb_digest().prop_map(Event::Published),
        arb_digest().prop_map(Event::Fetched),
        arb_digest().prop_map(Event::Verified),
        arb_digest().prop_map(Event::Staged),
        Just(Event::Interrupted),
        Just(Event::Refused),
        Just(Event::RollBackRequested),
        Just(Event::RollBackQueued),
        Just(Event::RollBackFailed),
        arb_digest().prop_map(Event::Asked),
        arb_digest().prop_map(Event::Booted),
        (arb_digest(), any::<bool>()).prop_map(|(d, c)| Event::SignInEnded(d, c)),
        arb_digest().prop_map(Event::SessionConfirmed),
    ]
}

fn arb_health() -> impl Strategy<Value = Health> {
    prop_oneof![
        (arb_digest(), 0u8..=4).prop_map(|(d, n)| Health::OnTrial(d, n)),
        arb_digest().prop_map(Health::Confirmed),
    ]
}

fn arb_record() -> impl Strategy<Value = Record> {
    let some = || prop::collection::vec(arb_digest(), 0..4);
    (
        some(),
        some(),
        prop::option::of(arb_digest()),
        prop::option::of(arb_health()),
        some(),
        prop::option::of(arb_digest()),
    )
        .prop_map(
            |(rejected, notified, asked, health, confirmed, pending_rollback_notice)| Record {
                rejected,
                notified,
                asked,
                health,
                confirmed,
                pending_rollback_notice,
            },
        )
}

fn returns(step: Step, record: Record, events: &[Event]) -> bool {
    std::panic::catch_unwind(|| {
        events
            .iter()
            .fold(State::resume(record), |state, event| step(state, *event).0)
    })
    .is_ok()
}

proptest! {
    #![proptest_config(Config { cases: 4096, ..Config::default() })]
    #[test]
    fn u6_step_total(record in arb_record(), events in prop::collection::vec(arb_event(), 0..80)) {
        prop_assert!(returns(step, record, &events));
    }
}

#[test]
fn u6_the_property_catches_a_step_that_panics() {
    fn mutant(state: State, event: Event) -> (State, Option<Command>) {
        assert!(!matches!(
            (state.phase(), event),
            (Phase::Downloading(_), Event::Interrupted)
        ));
        step(state, event)
    }
    let events = prop::collection::vec(arb_event(), 0..80);
    let result = same_cases(20_000).run(&events, |events| {
        prop_assert!(returns(mutant, Record::default(), &events));
        Ok(())
    });
    assert!(matches!(result, Err(TestError::Fail(..))), "{result:?}");
}

proptest! {
    /// A recorded tape replays to the same commands.
    #[test]
    fn a_recorded_tape_replays_to_the_same_commands(ops in arb_ops()) {
        let tape = run(step, &ops)?.tape;
        let mut state = State::default();
        for (event, command) in tape {
            match event {
                Some(event) => {
                    let (next, again) = step(state, event);
                    prop_assert_eq!(again, command);
                    state = next;
                }
                None => state = State::resume(state.record().clone()),
            }
        }
    }
}

/// One tape written out: an update, then the person goes back, then a newer image.
#[test]
fn a_written_tape_gives_these_commands() {
    let status = |booted, staged, rollback, queued| {
        Event::Status(Status {
            booted,
            staged,
            rollback,
            rollback_queued: queued,
            policy_enforced: true,
        })
    };
    let (a, b, c) = (d(0), d(1), d(2));
    let tick = Event::Tick(GOOD);
    let mut state = State::default();
    let mut play = |events: &[(Event, Option<Command>)]| {
        for (event, expected) in events {
            let (next, command) = step(std::mem::take(&mut state), *event);
            assert_eq!(command, *expected, "after {event:?}");
            state = next;
        }
        state = State::resume(state.record().clone());
    };
    use Command::{Fetch, Notify, QueryRegistry, ReadStatus, RollBack, Stage, Verify};
    play(&[
        (tick, Some(ReadStatus)),
        (status(a, None, None, false), Some(QueryRegistry)),
        (Event::Published(b), Some(Fetch(b))),
        (Event::Fetched(b), Some(Verify(b))),
        (Event::Verified(b), Some(ReadStatus)),
        (status(a, None, None, false), Some(Stage(b))),
        (Event::Staged(b), Some(Notify(b))),
    ]);
    // Restarted into B.
    play(&[
        (Event::RollBackRequested, Some(ReadStatus)),
        (status(b, None, Some(a), false), Some(RollBack)),
        // Asked again, and an older reading: a second `bootc rollback` would undo the first.
        (Event::RollBackRequested, None),
        (status(b, None, Some(a), false), None),
        (Event::RollBackQueued, None),
        (status(b, None, Some(a), true), None),
        (tick, Some(ReadStatus)),
        (status(b, None, Some(a), true), None),
    ]);
    // Restarted into A: B is not offered, C is, and the person may still ask for B.
    play(&[
        (tick, Some(ReadStatus)),
        (status(a, None, Some(b), false), Some(QueryRegistry)),
        (Event::Published(b), None),
        (tick, Some(ReadStatus)),
        (status(a, None, Some(b), false), Some(QueryRegistry)),
        (Event::Published(c), Some(Fetch(c))),
        (Event::Interrupted, None),
        (Event::Asked(b), None),
        (tick, Some(ReadStatus)),
        (status(a, None, Some(b), false), Some(QueryRegistry)),
        (Event::Published(b), Some(Fetch(b))),
    ]);
}

/// The stopgap's reasons not to download, each on its own (`image/check-update-stage.sh`).
#[test]
fn the_reasons_not_to_download_are_the_stopgaps() {
    let battery = |level| Conditions {
        battery: Some(level),
        ..GOOD
    };
    assert!(welcome(GOOD));
    assert!(welcome(battery(40)));
    assert!(!welcome(battery(39)));
    assert!(!welcome(Conditions {
        offline: true,
        ..GOOD
    }));
    assert!(!welcome(Conditions {
        metered: true,
        ..GOOD
    }));

    let base = Status {
        booted: d(0),
        staged: None,
        rollback: Some(d(9)),
        rollback_queued: false,
        policy_enforced: true,
    };
    let offered = |status: Status| {
        let (state, _) = step(State::default(), Event::Tick(GOOD));
        let (state, command) = step(state, Event::Status(status));
        command.is_some() && step(state, Event::Published(d(1))).1 == Some(Command::Fetch(d(1)))
    };
    assert!(offered(base));
    assert!(!offered(Status {
        policy_enforced: false,
        ..base
    }));
    assert!(!offered(Status {
        rollback_queued: true,
        ..base
    }));
    assert!(!offered(Status {
        rollback: Some(d(1)),
        ..base
    }));
}

/// The machine with `b` downloaded and verified, waiting for the reading before it stages.
fn verified(b: Digest, first: Status) -> State {
    [
        Event::Tick(GOOD),
        Event::Status(first),
        Event::Published(b),
        Event::Fetched(b),
        Event::Verified(b),
    ]
    .into_iter()
    .fold(State::default(), |state, event| step(state, event).0)
}

const ON_A: Status = Status {
    booted: Digest([0; 32]),
    staged: None,
    rollback: None,
    rollback_queued: false,
    policy_enforced: true,
};

/// Each rule is asked again of the reading taken just before staging.
#[test]
fn the_reading_just_before_staging_is_obeyed() {
    let b = d(1);
    let then = |status| step(verified(b, ON_A), Event::Status(status)).1;
    assert_eq!(then(ON_A), Some(Command::Stage(b)));
    for changed in [
        Status {
            policy_enforced: false,
            ..ON_A
        },
        Status {
            rollback_queued: true,
            ..ON_A
        },
        Status {
            rollback: Some(b),
            ..ON_A
        },
        Status { booted: b, ..ON_A },
    ] {
        assert_eq!(then(changed), None, "{changed:?}");
    }
}

/// The record remembers a rollback from the moment it is commanded: power may go before any
/// reading says it happened, and the rollback slot may move on.
#[test]
fn u4_a_rollback_is_remembered_from_the_command() {
    let (a, b, c) = (d(0), d(1), d(2));
    let on_b = Status {
        booted: b,
        rollback: Some(a),
        ..ON_A
    };
    let state = step(State::default(), Event::RollBackRequested).0;
    let (state, command) = step(state, Event::Status(on_b));
    assert_eq!(command, Some(Command::RollBack));
    let state = State::resume(state.record().clone());
    let state = step(state, Event::Tick(GOOD)).0;
    let state = step(
        state,
        Event::Status(Status {
            rollback: Some(c),
            ..ON_A
        }),
    )
    .0;
    assert_eq!(step(state, Event::Published(b)).1, None);
}

/// Asking for a rolled back image allows it once.
#[test]
fn u4_asking_for_an_image_is_spent_when_it_is_staged() {
    let b = d(1);
    let record = Record {
        rejected: vec![b],
        ..Record::default()
    };
    let mut state = step(State::resume(record), Event::Asked(b)).0;
    for event in [
        Event::Tick(GOOD),
        Event::Status(ON_A),
        Event::Published(b),
        Event::Fetched(b),
        Event::Verified(b),
        Event::Status(ON_A),
    ] {
        state = step(state, event).0;
    }
    assert_eq!(state.record().asked, Some(b));
    let state = step(state, Event::Staged(b)).0;
    assert_eq!(state.record().asked, None);
}

proptest! {
    #![proptest_config(Config { cases: 4096, ..Config::default() })]
    /// An answer about another image than the one in hand changes nothing.
    #[test]
    fn a_late_answer_changes_nothing(
        record in arb_record(),
        events in prop::collection::vec(arb_event(), 0..40),
        late in arb_digest(),
    ) {
        let state = events
            .iter()
            .fold(State::resume(record), |state, event| step(state, *event).0);
        for (answer, waited) in [
            (Event::Fetched(late), Phase::Downloading(late)),
            (Event::Verified(late), Phase::Verifying(late)),
            (Event::Staged(late), Phase::Staging(late)),
        ] {
            if state.phase() != waited {
                prop_assert_eq!(step(state.clone(), answer), (state.clone(), None));
            }
        }
    }
}
