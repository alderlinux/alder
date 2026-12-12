//! Alder Files's model.
//!
//! The browser's whole state is one value, changed by [`step`], which takes an [`Event`] and
//! returns the next [`State`] and the [`Command`] the app must carry out. [`view`] says what
//! the window shows, as `alder-view` data. Nothing here touches a toolkit or the machine, so
//! every behaviour is a test of plain values.

pub mod fixtures;

use alder_view::{EmptyState, IconName, Text, ViewError};

/// Everything the browser holds. The scaffold holds nothing yet: no folder is open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {}

/// Something that happened to the browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The window appeared.
    Started,
}

/// What the app must do after a [`step`].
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

/// What the window shows: the empty state of a browser with no folder open. Refuses only if a
/// literal here is not a valid view name, which a test rules out.
pub fn view(state: &State) -> Result<EmptyState, ViewError> {
    let State {} = state;
    Ok(EmptyState {
        icon: IconName::new("folder-symbolic")?,
        title: Text::new("No folder open"),
        body: None,
        actions: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_empty_model_says_no_folder_is_open() {
        let v = view(&fixtures::empty());
        assert_eq!(v.as_ref().map(|v| v.title.as_str()), Ok("No folder open"));
        assert_eq!(v.map(|v| v.actions.len()), Ok(0));
    }

    #[test]
    fn starting_changes_nothing_and_asks_for_nothing() {
        let (next, command) = step(fixtures::empty(), Event::Started);
        assert_eq!(next, fixtures::empty());
        assert_eq!(command, Command::None);
    }
}
