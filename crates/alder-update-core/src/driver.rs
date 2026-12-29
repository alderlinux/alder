//! The driver: it keeps the promises the machine asks for (`alder-update-kernel`'s own words).
//! The record is on disk before a command is carried out, commands are carried out one at a time
//! in the order they were returned, and each answer is fed back.

use std::collections::VecDeque;
use std::fmt;

use alder_domain::ImageDigest;
use alder_fileops::{FsError, Tree};
use alder_update_kernel::{Command, Conditions, Event, Record, State, step};

use crate::port::{Announce, Deployments, PortError, Registry};
use crate::record::{Loaded, RecordFile};
use crate::status::BootcStatus;
use crate::{from_kernel, to_kernel};

/// What comes from outside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    /// The timer, or the network coming up.
    Tick(Conditions),
    /// Something changed the deployments: read them.
    Look,
    /// The person asked for the previous system.
    RollBack,
    /// The person asked for this image, though it was rolled back from.
    Ask(ImageDigest),
    /// Early boot reported the running image before the login manager starts.
    Booted(ImageDigest),
    /// A user sign-in on this image ended (`confirmed`: whether the session had confirmed).
    SignInEnded {
        /// The running image when the sign-in ended.
        image: ImageDigest,
        /// Whether the session had confirmed before ending.
        confirmed: bool,
    },
    /// The user's session on this image reached the desk and stayed up for the confirmation
    /// window.
    SessionConfirmed(ImageDigest),
}

/// One step of the machine: what it was given and what it asked for. A tape of them replays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// The event.
    pub event: Event,
    /// The command it led to.
    pub command: Option<Command>,
}

/// Why the driver could not go on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DriverError {
    /// The record could not be saved. The command of that step was not carried out.
    Record(FsError),
}

impl fmt::Display for DriverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Record(e) => write!(f, "the update record could not be saved: {e}"),
        }
    }
}

impl std::error::Error for DriverError {}

/// The machine, its ports and its record. It blocks in [`run_one`](Driver::run_one) for as long
/// as the port takes.
#[derive(Debug)]
pub struct Driver<P, T> {
    ports: P,
    file: RecordFile<T>,
    saved: Record,
    state: State,
    last_status: Option<BootcStatus>,
    queue: VecDeque<Command>,
}

impl<P: Deployments + Registry + Announce, T: Tree> Driver<P, T> {
    /// Starts from the record on disk; [`Loaded`] says what was there, for the caller to log.
    ///
    /// # Errors
    ///
    /// The record is there and cannot be read.
    pub fn start(ports: P, file: RecordFile<T>) -> Result<(Self, Loaded), FsError> {
        let (saved, loaded) = file.load()?;
        let driver = Self {
            ports,
            file,
            state: State::resume(saved.clone()),
            saved,
            last_status: None,
            queue: VecDeque::new(),
        };
        Ok((driver, loaded))
    }

    /// Gives the machine something from outside. `None` if nothing could be given: a
    /// [`Input::Look`] whose reading failed.
    ///
    /// # Errors
    ///
    /// [`DriverError`].
    pub fn send(&mut self, input: Input) -> Result<Option<Step>, DriverError> {
        let event = match input {
            Input::Tick(conditions) => Some(Event::Tick(conditions)),
            Input::Look => self.read().ok(),
            Input::RollBack => Some(Event::RollBackRequested),
            Input::Ask(image) => to_kernel(&image).map(Event::Asked),
            Input::Booted(image) => to_kernel(&image).map(Event::Booted),
            Input::SignInEnded { image, confirmed } => {
                to_kernel(&image).map(|d| Event::SignInEnded(d, confirmed))
            }
            Input::SessionConfirmed(image) => to_kernel(&image).map(Event::SessionConfirmed),
        };
        event.map(|event| self.feed(event)).transpose()
    }

    /// Carries out the oldest command and feeds its answer back. `None` when there was nothing
    /// to do or the command has no answer.
    ///
    /// # Errors
    ///
    /// [`DriverError`].
    pub fn run_one(&mut self) -> Result<Option<Step>, DriverError> {
        let Some(command) = self.queue.pop_front() else {
            return Ok(None);
        };
        let answer = self.carry_out(command);
        answer.map(|event| self.feed(event)).transpose()
    }

    /// Carries out commands until none is left, and returns the steps the answers made.
    ///
    /// # Errors
    ///
    /// [`DriverError`].
    pub fn run(&mut self) -> Result<Vec<Step>, DriverError> {
        let mut steps = Vec::new();
        while !self.queue.is_empty() {
            steps.extend(self.run_one()?);
        }
        Ok(steps)
    }

    /// Where the machine is.
    pub const fn state(&self) -> &State {
        &self.state
    }

    /// The last full deployment status read from [`Deployments::status`].
    pub const fn last_status(&self) -> Option<&BootcStatus> {
        self.last_status.as_ref()
    }

    /// The command that is carried out next.
    pub fn next_command(&self) -> Option<Command> {
        self.queue.front().copied()
    }

    /// The ports.
    pub const fn ports(&self) -> &P {
        &self.ports
    }

    /// The ports, for a test to change the world behind them.
    pub const fn ports_mut(&mut self) -> &mut P {
        &mut self.ports
    }

    /// The ports and the record file, to start again as after a restart.
    pub fn into_parts(self) -> (P, RecordFile<T>) {
        (self.ports, self.file)
    }

    fn feed(&mut self, event: Event) -> Result<Step, DriverError> {
        let (state, command) = step(std::mem::take(&mut self.state), event);
        self.state = state;
        if *self.state.record() != self.saved {
            let record = self.state.record().clone();
            if let Err(e) = self.file.save(&record) {
                // The command is dropped, and the machine told that it failed.
                if let Some(command) = command {
                    let failed = failure(command, PortError::Interrupted);
                    self.state = step(std::mem::take(&mut self.state), failed).0;
                }
                return Err(DriverError::Record(e));
            }
            self.saved = record;
        }
        self.queue.extend(command);
        Ok(Step { event, command })
    }

    fn read(&mut self) -> Result<Event, PortError> {
        let status = self.ports.status()?;
        let reading = status.reading().ok_or(PortError::Refused)?;
        self.last_status = Some(status);
        Ok(Event::Status(reading))
    }

    fn carry_out(&mut self, command: Command) -> Option<Event> {
        let done = match command {
            Command::ReadStatus => self.read(),
            Command::QueryRegistry => self.ports.newest().and_then(|image| {
                to_kernel(&image)
                    .map(Event::Published)
                    .ok_or(PortError::Refused)
            }),
            Command::Fetch(digest) => image(digest)
                .and_then(|i| self.ports.fetch(&i))
                .map(|()| Event::Fetched(digest)),
            Command::Verify(digest) => image(digest)
                .and_then(|i| self.ports.verify(&i))
                .map(|()| Event::Verified(digest)),
            Command::Stage(digest) => image(digest)
                .and_then(|i| self.ports.stage(&i))
                .map(|()| Event::Staged(digest)),
            Command::RollBack => self.ports.roll_back().map(|()| Event::RollBackQueued),
            Command::Notify(digest) => {
                // Said at most once: a notification that could not be shown is not repeated, and
                // nothing in the machine waits for it. Never announce the already-booted digest
                // (Claim U8, #1430).
                let _shown = image(digest).and_then(|i| {
                    if self
                        .last_status
                        .as_ref()
                        .is_some_and(|s| s.booted.digest == i)
                    {
                        return Ok(());
                    }
                    self.ports.update_ready(&i)
                });
                return None;
            }
            Command::NotifyRolledBack(digest) => {
                // Said at most once, on the first confirmed session after an automatic rollback
                // (Claim U5, #1503).
                let _shown = image(digest).and_then(|i| self.ports.rolled_back(&i));
                return None;
            }
        };
        Some(done.unwrap_or_else(|e| failure(command, e)))
    }
}

fn image(digest: alder_update_kernel::Digest) -> Result<ImageDigest, PortError> {
    from_kernel(digest).ok_or(PortError::Refused)
}

/// The event that says `command` did not happen.
const fn failure(command: Command, error: PortError) -> Event {
    match (command, error) {
        (Command::RollBack, _) => Event::RollBackFailed,
        (_, PortError::Interrupted) => Event::Interrupted,
        (_, PortError::Refused) => Event::Refused,
    }
}
