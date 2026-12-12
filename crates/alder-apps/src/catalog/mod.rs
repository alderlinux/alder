//! The catalogue: the installed apps as values, the port that lists them, and the parser that
//! reads one. See the crate documentation for the public API.

mod entry;
mod fake;
mod mime;
mod parse;
mod port;

pub mod conformance;

pub use entry::{Action, AppEntry, GroveName, IconName, Origin};
pub use fake::{FakeApps, Fixture, Request};
pub use mime::{MimeError, MimeType};
pub use parse::parse_entry;
pub use port::{Apps, AppsError, Change, Subscription};

#[cfg(test)]
mod tests;
