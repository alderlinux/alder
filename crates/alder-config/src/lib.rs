//! Alder's configuration contract (RFC `config-in-dotfiles`, #593).
//!
//! Settings are TOML files in `~/.config/alder`, one per area, layered over `/etc/alder` and
//! the image's defaults. Every app's preferences and every Settings page are written against this
//! crate; nothing here touches a disk, a clock or a process.
//!
//! # The public API
//!
//! | Item | What it is |
//! | --- | --- |
//! | [`Area`], [`Schema`], [`Key`], [`Kind`], [`Fallback`] | An area and its typed keys, as `static` data |
//! | [`Value`], [`Config`] | A value; the value of every key of a schema |
//! | [`resolve`], [`Layer`], [`Source`] | Layers (user, admin, image) resolved over the defaults, never failing |
//! | [`Diagnostic`], [`Reason`], [`Severity`] | What is wrong or noted, with line and column |
//! | [`edit`], [`unset`], [`render`] | Change one key of a file's text, nothing else; a value as TOML text |
//! | [`reload`] | The sans-IO machine `step(State, Event) -> (State, Vec<Command>)` |
//! | [`write::plan`] | Where a write goes; a link is never replaced |
//! | [`ConfigStore`], [`FakeConfig`], [`conformance`] | The port, its in-memory fake and the suite both pass |
//! | [`areas`] | The desk's areas: appearance, desk, input, keys and backup |
//! | [`defaults_file`] | The image's commented default file for a schema |
//!
//! # An app declares its own area
//!
//! The area lives in the app's model crate. Reading and writing it is one call on a store; a test
//! uses [`FakeConfig`].
//!
//! ```
//! use alder_config::{Area, ConfigStore, FakeConfig, Fallback, Key, Kind, Schema, Value};
//!
//! pub static FONT_SIZE: Key = Key {
//!     path: "font_size",
//!     kind: Kind::Int { min: 6, max: 72 },
//!     fallback: Fallback::Int(11),
//!     description: "The text size in points.",
//!     earlier: &[],
//! };
//! static KEYS: [Key; 1] = [FONT_SIZE];
//! pub static TERMINAL: Schema = Schema::new(Area::new("apps/terminal"), &KEYS);
//!
//! let store = FakeConfig::new();
//! assert_eq!(store.get(&TERMINAL).0.int(&FONT_SIZE), 11);
//! store.set(&TERMINAL, &FONT_SIZE, Value::Int(13)).unwrap();
//! assert_eq!(store.get(&TERMINAL).0.int(&FONT_SIZE), 13);
//! ```
//!
//! A change to a signature in this crate is a new issue, not a drive-by.

pub mod areas;
mod config;
pub mod conformance;
mod defaults;
mod edit;
mod fake;
pub mod reload;
mod resolve;
mod schema;
mod store;
mod value;
pub mod write;

pub use config::{Config, Diagnostic, Layer, Origin, Source};
pub use defaults::defaults_file;
pub use edit::{EditError, edit, render, unset};
pub use fake::FakeConfig;
pub use resolve::{line_col, nearest, resolve, syntax_problem};
pub use schema::{Area, Fallback, Key, Schema};
pub use store::{ConfigStore, Publisher, SourceInfo, StoreError, Subscription, Update, Written};
pub use value::{Kind, Reason, Severity, Value, default_accent};

#[cfg(test)]
mod tests;
