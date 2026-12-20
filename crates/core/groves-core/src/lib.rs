//! Groves core: everything a Groves front end decides, with no IO.
//!
//! Podman's request and response types, the container specification as a
//! total function of a definition (claim E1), reconciliation with what
//! Podman reports (E3), honest stats, formatting and the card view model.
//! HTTP, the clock, the filesystem and GTK reach this crate only as
//! parameters and events.
#![forbid(unsafe_code)]

pub mod conformance;
// Start and entry for one managed row (#1031). Wired only into the staged service host
// (`groves-host`), which is not the live writer until the cutover (#960).
pub mod coordinator;
pub mod curated;
pub mod definition;
pub mod diagnosis;
pub mod export;
pub mod fake;
pub mod format;
pub mod history;
pub mod inside_paths;
pub mod jobs;
pub mod library;
pub mod limits;
pub mod location;
pub mod port;
pub mod profile;
pub mod reconcile;
pub mod record;
pub mod spec;
pub mod stats;
pub mod view;
pub mod wire;

pub use definition::{Definition, DefinitionFile, Options};
pub use groves_kernel as kernel;
pub mod launch;
pub mod update;
