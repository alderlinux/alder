//! Named states for `--fixture <name>` and for tests.

use crate::State;

/// The terminal with nothing open.
pub fn empty() -> State {
    State {}
}

/// A fixture by name, or `None` when there is no such fixture.
pub fn named(name: &str) -> Option<State> {
    match name {
        "empty" => Some(empty()),
        _ => None,
    }
}
