//! The grove lifecycle: `step(state, event) -> (state, command)`.
//!
//! The seven states and every transition are those of docs/design.md
//! ("States" and "State model"). A grove that does not exist is `None`.
//! Every pair not in the table is `Err(Rejected)`; the UI offers only what
//! the machine accepts (see `actions`).

use alloc::string::String;
use core::marker::PhantomData;

/// Which of the two entered states an update started from, and returns to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The container was stopped; it is started for the update and stopped after.
    Stopped,
    /// The container was running.
    Running,
}

/// What an `Error` state failed at. "Try again" and the sentence on the card
/// depend on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// Creating (also resetting and recreating).
    Creating,
    /// Starting.
    Starting,
    /// Updating, from the state it began in.
    Updating(Origin),
    /// Deleting.
    Deleting,
}

/// The cause of a failure, as text for the card and the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cause(pub String);

/// The seven states.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// First start in progress.
    Creating,
    /// The container exists and is not running.
    Stopped,
    /// The container is running.
    Running,
    /// A package update is running; remembers where it came from.
    Updating(Origin),
    /// Needs attention: what failed and why.
    Error(Operation, Cause),
    /// Podman has no container for this definition.
    ImageMissing,
    /// Removal in progress.
    Deleting,
}

/// A confirmation of Reset, which only the dialog constructs.
#[derive(Clone, Copy, Debug)]
pub struct ResetPermit(PhantomData<()>);

/// A confirmation of Delete, which only the dialog constructs.
#[derive(Clone, Copy, Debug)]
pub struct DeletePermit {
    /// Whether the grove's own home is moved to the Trash (default: kept).
    pub trash_home: bool,
}

impl ResetPermit {
    /// Called by the confirmation dialog when the user confirms Reset.
    #[must_use]
    pub fn confirmed_by_dialog() -> Self {
        Self(PhantomData)
    }
}

impl DeletePermit {
    /// Called by the confirmation dialog when the user confirms Delete.
    #[must_use]
    pub fn confirmed_by_dialog(trash_home: bool) -> Self {
        Self { trash_home }
    }
}

/// What can happen to a grove.
#[derive(Clone, Debug)]
pub enum Event {
    /// The user asked for a new grove.
    Create,
    /// First start finished.
    Created,
    /// The user cancelled while creating.
    CancelRequested,
    /// The cancellation finished; partial work was removed.
    Cancelled,
    /// An operation failed.
    Failed(Cause),
    /// Start, or either Open action on a stopped grove.
    Start,
    /// Stop.
    Stop,
    /// Podman reports the container running (started from elsewhere).
    ObservedRunning,
    /// Podman reports the container stopped (stopped from a terminal).
    ObservedStopped,
    /// Update packages.
    Update,
    /// The update finished.
    Finished,
    /// Try again, after an error.
    TryAgain,
    /// Dismiss the error; the grove is as observed.
    Dismiss {
        /// Whether Podman reports the container running.
        observed_running: bool,
    },
    /// Reset, confirmed.
    Reset(ResetPermit),
    /// Reconciliation found no container for this definition.
    ObservedMissing,
    /// Recreate after the image went missing.
    Recreate,
    /// Delete, confirmed.
    Delete(DeletePermit),
    /// Deletion finished.
    Deleted,
}

/// What the edge must do. The machine decides; the edge carries out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Nothing to do.
    None,
    /// Pull the image, create the container and start it for the first time.
    CreateContainer,
    /// Abort a creation in progress.
    AbortCreation,
    /// Remove partial containers and layers; keep an existing home.
    RemovePartial,
    /// Start the container.
    StartContainer,
    /// Stop the container.
    StopContainer,
    /// Run the distribution's upgrade; start the container first if asked.
    RunUpdate {
        /// Start the container before and stop it after.
        start_first: bool,
    },
    /// Rebuild the container from its image, keeping home and Projects.
    Rebuild,
    /// Stop if running, then remove.
    RemoveContainer {
        /// Whether the home goes to the Trash.
        trash_home: bool,
    },
    /// Send the completion notification.
    NotifyUpdated,
}

/// The result of a step: the new state (`None` = the grove no longer exists)
/// and the command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transition {
    /// The state after the event.
    pub state: Option<State>,
    /// What to carry out.
    pub command: Command,
}

/// The pair is not in the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rejected;

fn to(state: State, command: Command) -> Result<Transition, Rejected> {
    Ok(Transition {
        state: Some(state),
        command,
    })
}

fn origin_state(origin: Origin) -> State {
    match origin {
        Origin::Stopped => State::Stopped,
        Origin::Running => State::Running,
    }
}

fn gone(command: Command) -> Result<Transition, Rejected> {
    Ok(Transition {
        state: None,
        command,
    })
}

/// One step of the lifecycle. Total: every pair gives `Ok` or `Err`, never a panic.
///
/// # Errors
///
/// [`Rejected`] when the pair is not in the table; nothing changes then.
pub fn step(state: Option<&State>, event: Event) -> Result<Transition, Rejected> {
    match state {
        None => match event {
            Event::Create => to(State::Creating, Command::CreateContainer),
            Event::Created
            | Event::CancelRequested
            | Event::Cancelled
            | Event::Failed(_)
            | Event::Start
            | Event::Stop
            | Event::ObservedRunning
            | Event::ObservedStopped
            | Event::Update
            | Event::Finished
            | Event::TryAgain
            | Event::Dismiss { .. }
            | Event::Reset(_)
            | Event::ObservedMissing
            | Event::Recreate
            | Event::Delete(_)
            | Event::Deleted => Err(Rejected),
        },
        Some(State::Creating) => from_creating(event),
        Some(State::Stopped) => from_stopped(event),
        Some(State::Running) => from_running(event),
        Some(State::Updating(origin)) => from_updating(*origin, event),
        Some(State::Error(op, _)) => from_error(*op, event),
        Some(State::ImageMissing) => from_image_missing(event),
        Some(State::Deleting) => from_deleting(event),
    }
}

fn from_creating(event: Event) -> Result<Transition, Rejected> {
    match event {
        Event::Created => to(State::Running, Command::None),
        Event::CancelRequested => to(State::Creating, Command::AbortCreation),
        Event::Cancelled => gone(Command::RemovePartial),
        Event::Failed(cause) => to(State::Error(Operation::Creating, cause), Command::None),
        Event::Create
        | Event::Start
        | Event::Stop
        | Event::ObservedRunning
        | Event::ObservedStopped
        | Event::Update
        | Event::Finished
        | Event::TryAgain
        | Event::Dismiss { .. }
        | Event::Reset(_)
        | Event::ObservedMissing
        | Event::Recreate
        | Event::Delete(_)
        | Event::Deleted => Err(Rejected),
    }
}

fn from_stopped(event: Event) -> Result<Transition, Rejected> {
    match event {
        Event::Start => to(State::Running, Command::StartContainer),
        Event::ObservedRunning => to(State::Running, Command::None),
        Event::Update => to(
            State::Updating(Origin::Stopped),
            Command::RunUpdate { start_first: true },
        ),
        Event::Reset(_) => to(State::Creating, Command::Rebuild),
        Event::Delete(permit) => to(
            State::Deleting,
            Command::RemoveContainer {
                trash_home: permit.trash_home,
            },
        ),
        Event::ObservedMissing => to(State::ImageMissing, Command::None),
        Event::Create
        | Event::Created
        | Event::CancelRequested
        | Event::Cancelled
        | Event::Failed(_)
        | Event::Stop
        | Event::ObservedStopped
        | Event::Finished
        | Event::TryAgain
        | Event::Dismiss { .. }
        | Event::Recreate
        | Event::Deleted => Err(Rejected),
    }
}

fn from_running(event: Event) -> Result<Transition, Rejected> {
    match event {
        Event::Stop => to(State::Stopped, Command::StopContainer),
        Event::ObservedStopped => to(State::Stopped, Command::None),
        // Start is optimistic: the card is Running at once, and a failed start
        // lands here (an addition to the design's table, for Operation::Starting).
        Event::Failed(cause) => to(State::Error(Operation::Starting, cause), Command::None),
        Event::Update => to(
            State::Updating(Origin::Running),
            Command::RunUpdate { start_first: false },
        ),
        Event::Reset(_) => to(State::Creating, Command::Rebuild),
        Event::Delete(permit) => to(
            State::Deleting,
            Command::RemoveContainer {
                trash_home: permit.trash_home,
            },
        ),
        Event::ObservedMissing => to(State::ImageMissing, Command::None),
        Event::Create
        | Event::Created
        | Event::CancelRequested
        | Event::Cancelled
        | Event::Start
        | Event::ObservedRunning
        | Event::Finished
        | Event::TryAgain
        | Event::Dismiss { .. }
        | Event::Recreate
        | Event::Deleted => Err(Rejected),
    }
}

fn from_updating(origin: Origin, event: Event) -> Result<Transition, Rejected> {
    match event {
        Event::Finished => to(origin_state(origin), Command::NotifyUpdated),
        Event::Failed(cause) => to(
            State::Error(Operation::Updating(origin), cause),
            Command::None,
        ),
        Event::Create
        | Event::Created
        | Event::CancelRequested
        | Event::Cancelled
        | Event::Start
        | Event::Stop
        | Event::ObservedRunning
        | Event::ObservedStopped
        | Event::Update
        | Event::TryAgain
        | Event::Dismiss { .. }
        | Event::Reset(_)
        | Event::ObservedMissing
        | Event::Recreate
        | Event::Delete(_)
        | Event::Deleted => Err(Rejected),
    }
}

fn from_error(op: Operation, event: Event) -> Result<Transition, Rejected> {
    match event {
        Event::TryAgain => match op {
            Operation::Creating => to(State::Creating, Command::CreateContainer),
            Operation::Starting => to(State::Running, Command::StartContainer),
            Operation::Updating(origin) => to(
                State::Updating(origin),
                Command::RunUpdate {
                    start_first: matches!(origin, Origin::Stopped),
                },
            ),
            Operation::Deleting => to(
                State::Deleting,
                Command::RemoveContainer { trash_home: false },
            ),
        },
        Event::Dismiss { observed_running } => to(
            if observed_running {
                State::Running
            } else {
                State::Stopped
            },
            Command::None,
        ),
        Event::Reset(_) => to(State::Creating, Command::Rebuild),
        Event::Delete(permit) => to(
            State::Deleting,
            Command::RemoveContainer {
                trash_home: permit.trash_home,
            },
        ),
        Event::ObservedMissing => to(State::ImageMissing, Command::None),
        Event::Create
        | Event::Created
        | Event::CancelRequested
        | Event::Cancelled
        | Event::Failed(_)
        | Event::Start
        | Event::Stop
        | Event::ObservedRunning
        | Event::ObservedStopped
        | Event::Update
        | Event::Finished
        | Event::Recreate
        | Event::Deleted => Err(Rejected),
    }
}

fn from_image_missing(event: Event) -> Result<Transition, Rejected> {
    match event {
        Event::Recreate => to(State::Creating, Command::CreateContainer),
        Event::Delete(permit) => to(
            State::Deleting,
            Command::RemoveContainer {
                trash_home: permit.trash_home,
            },
        ),
        Event::ObservedMissing => to(State::ImageMissing, Command::None),
        Event::Create
        | Event::Created
        | Event::CancelRequested
        | Event::Cancelled
        | Event::Failed(_)
        | Event::Start
        | Event::Stop
        | Event::ObservedRunning
        | Event::ObservedStopped
        | Event::Update
        | Event::Finished
        | Event::TryAgain
        | Event::Dismiss { .. }
        | Event::Reset(_)
        | Event::Deleted => Err(Rejected),
    }
}

fn from_deleting(event: Event) -> Result<Transition, Rejected> {
    match event {
        Event::Deleted => gone(Command::None),
        Event::Failed(cause) => to(State::Error(Operation::Deleting, cause), Command::None),
        Event::Create
        | Event::Created
        | Event::CancelRequested
        | Event::Cancelled
        | Event::Start
        | Event::Stop
        | Event::ObservedRunning
        | Event::ObservedStopped
        | Event::Update
        | Event::Finished
        | Event::TryAgain
        | Event::Dismiss { .. }
        | Event::Reset(_)
        | Event::ObservedMissing
        | Event::Recreate
        | Event::Delete(_) => Err(Rejected),
    }
}
