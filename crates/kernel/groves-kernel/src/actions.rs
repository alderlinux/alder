//! What a card may offer. Derived from the machine, so the UI offers exactly
//! what `step` accepts.

use crate::lifecycle::{step, DeletePermit, Event, Operation, ResetPermit, State};

/// The actions available on one card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    /// Open terminal (starts a stopped grove).
    pub open_terminal: bool,
    /// Open VS Code (starts a stopped grove).
    pub open_code: bool,
    /// Start.
    pub start: bool,
    /// Stop.
    pub stop: bool,
    /// Update packages.
    pub update: bool,
    /// Reset.
    pub reset: bool,
    /// Delete.
    pub delete: bool,
    /// Cancel creation.
    pub cancel: bool,
    /// Recreate (image missing).
    pub recreate: bool,
    /// Try again (error).
    pub try_again: bool,
    /// Dismiss (error).
    pub dismiss: bool,
    /// Show the update log.
    pub show_log: bool,
}

fn accepts(state: &State, event: Event) -> bool {
    step(Some(state), event).is_ok()
}

/// The actions for a state. Every machine-driven action is decided by calling
/// `step`; only the two Open actions and the log follow the design's table.
#[must_use]
pub fn offered(state: &State) -> Actions {
    let enterable = match state {
        State::Stopped | State::Running | State::Updating(_) => true,
        // Creation failed: there is no container yet.
        State::Error(op, _) => !matches!(op, Operation::Creating),
        State::Creating | State::ImageMissing | State::Deleting => false,
    };
    Actions {
        open_terminal: enterable,
        open_code: enterable,
        start: accepts(state, Event::Start),
        stop: accepts(state, Event::Stop),
        update: accepts(state, Event::Update),
        reset: accepts(state, Event::Reset(ResetPermit::confirmed_by_dialog())),
        delete: accepts(
            state,
            Event::Delete(DeletePermit::confirmed_by_dialog(false)),
        ),
        cancel: accepts(state, Event::CancelRequested),
        recreate: accepts(state, Event::Recreate),
        try_again: accepts(state, Event::TryAgain),
        dismiss: accepts(
            state,
            Event::Dismiss {
                observed_running: false,
            },
        ),
        show_log: matches!(state, State::Updating(_)),
    }
}
