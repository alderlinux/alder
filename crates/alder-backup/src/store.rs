//! Carrying a run out: the [`Store`] port that performs one command, and [`drive`], which feeds
//! the run machine its events. The service implements `Store` over the real filesystems;
//! [`MemStore`](crate::memstore::MemStore) implements it in memory, with faults.

use crate::listing::Listing;
use crate::manifest::GroveRecord;
use crate::plan::RestoreStep;
use crate::port::{GroveSource, SourceError};
use crate::run::{BackupCommand, Command, Event, Fault, RestoreCommand, State, step};
use crate::types::GroveState;
use crate::types::Status;

/// The effects of a run. Each call is one effect, and it either happened or it did not (the
/// adapter's assumption for a rename, an exchange and a sync).
pub trait Store {
    fn backup(&mut self, command: &BackupCommand) -> Result<(), Fault>;
    /// Only [`RestoreCommand::Step`]; a rebuild goes to the [`GroveSource`].
    fn restore(&mut self, step: &RestoreStep) -> Result<(), Fault>;
    /// Called once when a restore has ended without failing: the place to do what had to wait
    /// until every file was in (a read-only folder's mode). Failing it fails nothing: the files are in.
    fn finish(&mut self) -> Result<(), Fault> {
        Ok(())
    }
}

/// What a run reads before it plans: three walks.
pub trait Walk {
    /// Home, with `/` as Home.
    fn home(&self) -> Result<Listing, Fault>;
    /// The last backup's `Home/`; empty when there is none.
    fn last(&self) -> Result<Listing, Fault>;
}

/// How far [`drive`] got.
#[derive(Debug)]
pub struct Driven {
    pub state: State,
    /// Effects performed.
    pub effects: usize,
}

fn rebuilt(source: &dyn GroveSource, record: &GroveRecord) -> GroveState {
    match source.rebuild(record) {
        Ok(()) => GroveState::Running,
        Err(SourceError::NameTaken(_)) => GroveState::Skipped,
        Err(SourceError::Failed(words)) => GroveState::Failed(words),
    }
}

/// Runs `start` to its end. `cancel` is asked between effects. `limit` stops the run after that
/// many effects without any cleanup, as if the process were killed: for fault tests.
pub fn drive(
    store: &mut dyn Store,
    groves: &dyn GroveSource,
    start: Event,
    cancel: &dyn Fn() -> bool,
    limit: Option<usize>,
) -> Driven {
    drive_observed(store, groves, start, cancel, limit, &mut |_| {})
}

/// [`drive`], telling `observe` the state after every step: how a service follows a run.
pub fn drive_observed(
    store: &mut dyn Store,
    groves: &dyn GroveSource,
    start: Event,
    cancel: &dyn Fn() -> bool,
    limit: Option<usize>,
    observe: &mut dyn FnMut(&State),
) -> Driven {
    let (mut state, mut commands) = step(State::Idle, start);
    observe(&state);
    let mut effects = 0usize;
    loop {
        let Some(command) = commands.pop() else {
            if matches!(state, State::Ended(Status::Restored(_))) {
                store.finish().unwrap_or_default();
            }
            return Driven { state, effects };
        };
        if limit.is_some_and(|l| effects >= l) {
            return Driven { state, effects };
        }
        // Cancel is taken between effects; a machine that has nothing left to cancel ignores it.
        if state.is_running() && cancel() {
            let (next, cmds) = step(state.clone(), Event::Cancel);
            if next != state {
                state = next;
                observe(&state);
                commands = cmds;
                continue;
            }
        }
        effects = effects.saturating_add(1);
        let event = match &command {
            Command::Backup(c) => match store.backup(c) {
                Ok(()) => Event::Finished,
                Err(f) => Event::Failed(f),
            },
            Command::Restore(RestoreCommand::Step(s)) => match store.restore(s) {
                Ok(()) => Event::Finished,
                Err(f) => Event::Failed(f),
            },
            Command::Restore(RestoreCommand::Rebuild(r)) => Event::Rebuilt(rebuilt(groves, r)),
        };
        let (next, cmds) = step(state, event);
        state = next;
        commands = cmds;
        observe(&state);
    }
}
