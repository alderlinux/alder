//! Start and entry for one managed row, in one owner epoch. The edge must
//! supply a unique epoch, both ownership checks, and quiescent reconciliation
//! with verified labels (never the fallback by name). A lost owner cannot
//! return; draining its dispatched work under the lock belongs to the edge.

use crate::kernel::{self, GroveId, GroveName};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnerEpoch(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Serial(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Job {
    pub owner: OwnerEpoch,
    pub serial: Serial,
}

/// All 64 hex digits, decoded. No names or short IDs as dispatch addresses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerId(pub [u8; 32]);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub name: GroveName,
    pub grove: GroveId,
    pub container: ContainerId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Start,
    Entry,
    /// Conflicts with this job; no other mutation is driven here.
    OtherMutation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Start,
    Inspect,
}

/// Revalidate the pinned target at dispatch. The worker echoes this whole
/// key, separately from the identity it actually observed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effect {
    pub job: Job,
    pub target: Target,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    Started,
    /// Freshly inspected, running and ready for entry.
    Ready(Target),
    Failed,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Acquired(OwnerEpoch),
    /// Taken after this serial (zero at startup), not an old initial scan.
    Reconciled(OwnerEpoch, Serial, Target, kernel::State),
    Request(OwnerEpoch, Target, Intent),
    Reply(Effect, Report),
    Lost(OwnerEpoch),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Unavailable,
    Mismatch,
    Conflict,
    Exhausted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ready,
    Failed,
    Replaced,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    None,
    Refused(Refusal),
    Joined(Job),
    Dispatch(Effect),
    Finished(Effect, Outcome),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    Unowned,
    Reconciling,
    Idle(Target, kernel::State),
    Pending(Effect),
    Uncertain,
    Lost,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    owner: OwnerEpoch,
    last: Serial,
    phase: Phase,
}

impl State {
    pub fn new(owner: OwnerEpoch) -> Self {
        Self {
            owner,
            last: Serial(0),
            phase: Phase::Unowned,
        }
    }

    fn dispatch(&mut self, effect: Effect) -> Command {
        self.phase = Phase::Pending(effect.clone());
        Command::Dispatch(effect)
    }

    fn request(&mut self, owner: OwnerEpoch, target: Target, intent: Intent) -> Command {
        if self.owner != owner {
            return Command::Refused(Refusal::Unavailable);
        }
        let observed = match &self.phase {
            Phase::Unowned | Phase::Reconciling | Phase::Uncertain | Phase::Lost => {
                return Command::Refused(Refusal::Unavailable);
            }
            Phase::Idle(current, _)
            | Phase::Pending(Effect {
                target: current, ..
            }) if *current != target => return Command::Refused(Refusal::Mismatch),
            Phase::Idle(..) | Phase::Pending(_)
                if !matches!(intent, Intent::Start | Intent::Entry) =>
            {
                return Command::Refused(Refusal::Conflict);
            }
            Phase::Pending(effect) => return Command::Joined(effect.job),
            Phase::Idle(_, observed) => observed,
        };
        // Use only the kernel's command, never its optimistic Running state.
        let action = if *observed == kernel::State::Running {
            Action::Inspect
        } else if kernel::step(Some(observed), kernel::Event::Start).map(|t| t.command)
            == Ok(kernel::Command::StartContainer)
        {
            Action::Start
        } else {
            return Command::Refused(Refusal::Conflict);
        };
        let Some(next) = self.last.0.checked_add(1) else {
            return Command::Refused(Refusal::Exhausted);
        };
        self.last = Serial(next);
        let job = Job {
            owner,
            serial: self.last,
        };
        self.dispatch(Effect {
            job,
            target,
            action,
        })
    }

    fn reply(&mut self, effect: Effect, report: Report) -> Command {
        if !matches!(&self.phase, Phase::Pending(expected) if expected == &effect) {
            return Command::None;
        }
        let (phase, outcome) = match (effect.action, report) {
            (Action::Start, Report::Started) => {
                return self.dispatch(Effect {
                    action: Action::Inspect,
                    ..effect
                });
            }
            (Action::Inspect, Report::Ready(actual)) if actual == effect.target => {
                (Phase::Idle(actual, kernel::State::Running), Outcome::Ready)
            }
            (Action::Inspect, Report::Ready(_)) => (Phase::Reconciling, Outcome::Replaced),
            (Action::Start, Report::Ready(_)) | (Action::Inspect, Report::Started) => {
                return Command::None
            }
            (Action::Start | Action::Inspect, Report::Failed) => {
                (Phase::Reconciling, Outcome::Failed)
            }
            // No evidence in this slice can discharge an uncertain external effect.
            (Action::Start | Action::Inspect, Report::Unknown) => {
                (Phase::Uncertain, Outcome::Unknown)
            }
        };
        self.phase = phase;
        Command::Finished(effect, outcome)
    }
}

#[must_use]
pub fn step(mut state: State, event: Event) -> (State, Command) {
    let command = match event {
        Event::Acquired(owner) => {
            if owner == state.owner && state.phase == Phase::Unowned {
                state.phase = Phase::Reconciling;
            }
            Command::None
        }
        Event::Reconciled(owner, after, target, observed) => {
            if owner == state.owner && after == state.last && state.phase == Phase::Reconciling {
                state.phase = Phase::Idle(target, observed);
            }
            Command::None
        }
        Event::Request(owner, target, intent) => state.request(owner, target, intent),
        Event::Reply(effect, report) => state.reply(effect, report),
        Event::Lost(owner) => {
            if owner == state.owner {
                if let Phase::Pending(effect) = std::mem::replace(&mut state.phase, Phase::Lost) {
                    return (state, Command::Finished(effect, Outcome::Unknown));
                }
            }
            Command::None
        }
    };
    (state, command)
}

#[cfg(test)]
mod tests;
