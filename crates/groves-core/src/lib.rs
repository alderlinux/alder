//! Shared Groves contract: locations, ports, fakes, definitions, records, jobs,
//! curated image metadata, container specs and Podman wire shapes. Pure Rust; no I/O.
//!
//! Groves-private UI and coordinator model logic lives in `groves-model` (`apps/groves/model`).

pub use groves_kernel as kernel;

pub mod conformance;
pub mod curated;
pub mod definition;
pub mod entry;
pub mod fake;
pub mod init;
pub mod inside_paths;
pub mod jobs;
pub mod launch;
pub mod location;
pub mod port;
pub mod record;
pub mod spec;
pub mod wire;
