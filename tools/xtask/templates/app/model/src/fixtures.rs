//! Named states for `--fixture <name>` and for tests.
//!
//! A fixture that copies a mockup says which one in `tools/xtask/fixture-mockups.toml`, and
//! `cargo xtask fixtures` checks that its strings are in the mockup's source.

use crate::State;

/// Every fixture's name, for `--fixture` and for the tests that run each one.
pub const NAMES: &[&str] = &["empty"];

/// The app with nothing open.
pub fn empty() -> State {
    State {}
}

/// A fixture by name, or `None` when there is no such fixture. Every name in [`NAMES`] has an
/// arm here, and the window can draw every state this returns (a test holds both).
pub fn named(name: &str) -> Option<State> {
    match name {
        "empty" => Some(empty()),
        _ => None,
    }
}
