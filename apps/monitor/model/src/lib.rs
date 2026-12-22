//! Monitor's state and view. Counter snapshots come from the caller, never from I/O here.
//!
//! Use [`fixtures::named`] for the scaffold or either Overview fixture.
//! Pass its [`State::readings`] to [`overview()`] when present.

pub mod apps;
mod directory;
pub mod ending;
pub mod fixtures;
pub use directory::Directory;
mod groups;
pub mod link;
pub mod network;
mod overview;
pub mod processor;
mod readings;
mod sampling;
pub mod storage;
pub use sampling::{Sample, Sampler};

pub use groups::{Consumer, Consumers, Detail, GroveView, MemoryUse, ProcessSummary, ProcessorUse};
pub use overview::*;
pub use readings::*;

#[cfg(test)]
mod tests;

pub use alder_view::EmptyState;
use alder_view::{IconName, Text, ViewError};

/// A named fixture carries its readings through startup unchanged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The sample for the Overview, absent before the first reading.
    pub readings: Option<Readings>,
    /// Ends in progress, scripted by a fixture.
    pub ending: ending::Ending,
    /// Text already in the search field.
    pub query: String,
}

/// Input to the Monitor model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The app is preparing its first view.
    Started,
}

/// Work requested of the app by a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// No effect to perform.
    None,
}

/// Starting the scaffold does not request a sample.
pub fn step(state: State, event: Event) -> (State, Command) {
    match event {
        Event::Started => (state, Command::None),
    }
}

/// The scaffold’s empty page. For a populated state use [`overview()`] on
/// [`State::readings`]; missing readings are not evidence of idle.
///
/// # Errors
/// Returns a [`ViewError`] if the empty state's icon name is invalid.
pub fn view(_state: &State) -> Result<EmptyState, ViewError> {
    Ok(EmptyState {
        icon: IconName::new("gauge")?,
        title: Text::new("No readings yet"),
        body: None,
        actions: Vec::new(),
    })
}

#[cfg(test)]
mod scaffold_tests {
    use super::*;

    #[test]
    fn starting_preserves_the_empty_state_without_requesting_io() {
        assert_eq!(
            step(State::default(), Event::Started),
            (fixtures::empty(), Command::None)
        );
    }

    #[test]
    fn empty_fixture_has_no_actions() {
        assert_eq!(fixtures::named("empty"), Some(fixtures::empty()));
        assert_eq!(fixtures::named("unknown"), None);
        let page = view(&fixtures::empty());
        assert_eq!(
            page.as_ref().map(|p| p.title.as_str()),
            Ok("No readings yet")
        );
        assert_eq!(page.map(|p| p.actions.len()), Ok(0));
    }
}
