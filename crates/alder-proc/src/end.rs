//! The End and Force quit machine (mockup `14e`): End asks the process to quit; Force quit is
//! offered only after ten seconds, and only the dialog can grant it.
//!
//! `step(state, event) -> (state, command)`; the clock is in the events (a logical clock), and
//! the driver reports whether the process still exists (it calls [`Procs::find`](crate::Procs),
//! which is where PS2 applies). Sending the signals is the adapter's.
//!
//! The only commands are [`EndCommand::Terminate`] and [`EndCommand::Kill`], and both name a
//! [`ProcessRef`]. There is no command that signals a container, so a grove cannot be stopped
//! from here: stopping a grove is an event to Groves' machine (PS4).

use crate::{Millis, ProcessRef};

/// How long after `Terminate` Force quit is offered.
pub const FORCE_QUIT_AFTER: Millis = Millis::new(10_000);

/// Granted by the Force quit dialog (`14e`) and by nothing else. Without it `step` never emits
/// [`EndCommand::Kill`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForceQuitPermit {
    process: ProcessRef,
}

impl ForceQuitPermit {
    /// The user confirmed Force quit for `process`.
    pub const fn confirmed(process: ProcessRef) -> Self {
        Self { process }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndState {
    /// Nothing in progress.
    Idle,
    /// `Terminate` was sent for `process` at `since`; `now` and `present` are the latest
    /// observation.
    Ending {
        process: ProcessRef,
        since: Millis,
        now: Millis,
        present: bool,
    },
    /// `Kill` was sent.
    Killing { process: ProcessRef },
    /// The process is gone.
    Finished { process: ProcessRef },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndEvent {
    /// The user chose End.
    EndRequested { process: ProcessRef, now: Millis },
    /// The driver looked again: is the process still there?
    Observed { now: Millis, present: bool },
    /// The user chose Force quit in the dialog.
    ForceQuitRequested {
        process: ProcessRef,
        now: Millis,
        permit: Option<ForceQuitPermit>,
    },
}

/// What the driver must do. Signals only, and only to a process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndCommand {
    /// `SIGTERM`.
    Terminate(ProcessRef),
    /// `SIGKILL`.
    Kill(ProcessRef),
}

impl EndCommand {
    /// The signal to send and whom to send it to, for the [`Signals`](crate::Signals) port.
    pub fn signal(self) -> (ProcessRef, crate::Signal) {
        match self {
            EndCommand::Terminate(process) => (process, crate::Signal::Terminate),
            EndCommand::Kill(process) => (process, crate::Signal::Kill),
        }
    }
}

/// The next state and the command to carry out, if any. Total: every state and event has a result.
pub fn step(state: EndState, event: EndEvent) -> (EndState, Option<EndCommand>) {
    match (state, event) {
        (EndState::Idle | EndState::Finished { .. }, EndEvent::EndRequested { process, now }) => (
            EndState::Ending {
                process,
                since: now,
                now,
                present: true,
            },
            Some(EndCommand::Terminate(process)),
        ),
        (EndState::Ending { process, since, .. }, EndEvent::Observed { now, present }) => {
            if present {
                (
                    EndState::Ending {
                        process,
                        since,
                        now,
                        present,
                    },
                    None,
                )
            } else {
                (EndState::Finished { process }, None)
            }
        }
        (EndState::Killing { process }, EndEvent::Observed { present, .. }) => {
            if present {
                (state, None)
            } else {
                (EndState::Finished { process }, None)
            }
        }
        (
            EndState::Ending {
                process,
                since,
                present,
                ..
            },
            EndEvent::ForceQuitRequested {
                process: target,
                now,
                permit,
            },
        ) => {
            let waited = now.get().saturating_sub(since.get()) >= FORCE_QUIT_AFTER.get();
            let permitted = permit == Some(ForceQuitPermit::confirmed(process));
            if target == process && present && waited && permitted {
                (
                    EndState::Killing { process },
                    Some(EndCommand::Kill(process)),
                )
            } else {
                (state, None)
            }
        }
        // Everything else is not accepted in this state: the state does not change.
        (EndState::Idle, EndEvent::Observed { .. } | EndEvent::ForceQuitRequested { .. })
        | (EndState::Ending { .. } | EndState::Killing { .. }, EndEvent::EndRequested { .. })
        | (EndState::Killing { .. }, EndEvent::ForceQuitRequested { .. })
        | (
            EndState::Finished { .. },
            EndEvent::Observed { .. } | EndEvent::ForceQuitRequested { .. },
        ) => (state, None),
    }
}

/// The actions a state accepts for `target`, found by asking [`step`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offered {
    pub end: bool,
    pub force_quit: bool,
}

/// Whether End and Force quit are offered for `target` in `state`: each is offered exactly when
/// `step` would emit its command for it (Force quit is probed with the permit the dialog would
/// grant, so what is tested is the time, presence and process conditions).
pub fn offered(state: EndState, target: ProcessRef) -> Offered {
    let now = match state {
        EndState::Ending { now, .. } => now,
        EndState::Idle | EndState::Killing { .. } | EndState::Finished { .. } => Millis::new(0),
    };
    let end = matches!(
        step(
            state,
            EndEvent::EndRequested {
                process: target,
                now
            }
        )
        .1,
        Some(EndCommand::Terminate(_))
    );
    let force_quit = matches!(
        step(
            state,
            EndEvent::ForceQuitRequested {
                process: target,
                now,
                permit: Some(ForceQuitPermit::confirmed(target)),
            }
        )
        .1,
        Some(EndCommand::Kill(_))
    );
    Offered { end, force_quit }
}
