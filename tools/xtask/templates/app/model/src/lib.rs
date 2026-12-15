//! Alder {{Name}}'s model.
//!
//! The app's whole state is one value, changed by [`step`], which takes an [`Event`] and
//! returns the next [`State`] and the [`Command`] the app must carry out. [`view`] says what
//! the window shows, as `alder-view` data. Nothing here touches a toolkit or the machine, so
//! every behaviour is a test of plain values.

pub mod fixtures;

use alder_view::{EmptyState, IconName, Text, ViewError};

/// Everything the app holds. The scaffold holds nothing yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {}

/// Something that happened to the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The window appeared.
    Started,
}

/// What the app must do after a [`step`]. The binary matches it with no wildcard, so a new
/// variant is a compile error there until the app carries it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Nothing.
    None,
}

/// The next state and the command to carry out. Total: every event has an answer.
pub fn step(state: State, event: Event) -> (State, Command) {
    match event {
        Event::Started => (state, Command::None),
    }
}

/// What the window shows. Every state a fixture or a test can reach must come back `Ok`, and
/// the window draws exactly what this returns: when the view grows a second shape, the binary's
/// `match` on it stops compiling until it draws that shape too. Refuses only if a literal here
/// is not a valid view name, which a test rules out.
pub fn view(state: &State) -> Result<EmptyState, ViewError> {
    let State {} = state;
    Ok(EmptyState {
        icon: IconName::new("application-x-executable-symbolic")?,
        title: Text::new("Nothing open"),
        body: None,
        actions: Vec::new(),
    })
}

#[cfg(test)]
mod tests;
