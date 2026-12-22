//! Groves service: the coordinator and the job host, with no toolkit (#957).
//!
//! The windowed app used to hold all of this in its component: the list of
//! groves with their lifecycle states, the reconciliation with what Podman
//! reports, the background jobs that carry out the lifecycle's commands, and
//! the rows the bus interface publishes. They live here instead, so a process
//! with no display (the service the bus activates, the command line) can run
//! the same code the window runs, and the window only presents it.
//!
//! * [`roster`]: the groves as the app knows them, [`roster::apply`] (the
//!   lifecycle machine's `step`) and [`roster::merge`] (a Podman snapshot).
//! * [`jobs`]: every blocking call to the engine, on its own thread, reporting
//!   an [`Outcome`] to a [`Sink`].
//! * [`snapshot`]: the rows of `dev.alderlinux.Groves1` and what changed
//!   between two publications.
//!
//! Nothing here names GTK, GLib or Relm4. The decisions stay in
//! `groves-kernel` and `groves-core`; this crate wires them to the engine.

pub mod jobs;
mod outcome;
pub mod roster;
pub mod snapshot;

pub use outcome::{Outcome, Sink};
