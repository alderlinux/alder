//! Groves kernel: nominal types and the grove lifecycle machine.
//!
//! Everything here is plain safe Rust over plain values: no IO, no clock, no
//! floats, no maps, no dependencies, `no_std` plus `alloc`. HTTP, D-Bus, the
//! filesystem and GTK reach it only as events and parameters.
//!
//! Claims (docs/design.md, "State model"; Groves RFC P1 to P8) are
//! *property-tested* in `tests/lifecycle_props.rs`. They are not machine
//! proved: no Lean proof exists for this crate yet.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod actions;
pub mod ids;
pub mod lifecycle;
pub mod rebuild;

pub use actions::{offered, Actions};
pub use ids::{GroveId, GroveName, IdError, ImageDigest, ImageRef};
pub use lifecycle::{
    step, Cause, Command, DeletePermit, Event, Operation, Origin, Rejected, ResetPermit, State,
    Transition,
};
