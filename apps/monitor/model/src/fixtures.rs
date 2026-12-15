//! Named states for `--fixture <name>` and for tests.

use crate::State;

/// Monitor without any readings.
pub fn empty() -> State {
    State::default()
}

/// A fixture by name, or `None` when there is no such fixture.
pub fn named(name: &str) -> Option<State> {
    match name {
        "empty" => Some(empty()),
        _ => None,
    }
}
