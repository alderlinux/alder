//! Monitor's state and view. No toolkit or live machine readings.

pub mod fixtures;

pub use alder_view::EmptyState;
use alder_view::{IconName, Text, ViewError};

/// Monitor before the first reading.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {}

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

/// Missing readings are not zeroes or evidence that the machine is idle.
///
/// # Errors
/// Returns a [`ViewError`] if the empty state's icon name is invalid.
pub fn view(State {}: &State) -> Result<EmptyState, ViewError> {
    Ok(EmptyState {
        icon: IconName::new("gauge")?,
        title: Text::new("No readings yet"),
        body: None,
        actions: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starting_preserves_the_empty_state_without_requesting_io() {
        assert_eq!(
            step(State::default(), Event::Started),
            (fixtures::empty(), Command::None)
        );
    }

    #[test]
    fn empty_is_the_only_fixture_and_has_no_actions() {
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
