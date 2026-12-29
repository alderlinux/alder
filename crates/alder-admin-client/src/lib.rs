//! `dev.alderlinux.Admin1` at `/dev/alderlinux/Admin1`: `alder_admin::Admin` over the system bus.
//!
//! - [`Client`] implements [`alder_admin::Admin`]; [`BusSignals`] implements
//!   [`alder_proc::Signals`] through `SignalProcess`, so Monitor's End machine is the same code
//!   for both routes.
//! - [`serve`] exports any [`alder_admin::AsyncBackend`] at the object: the service's real one,
//!   and the tests' over a private bus. It looks up the caller asynchronously and completes each
//!   invocation without blocking the main loop.
//! - The interface is the XML `alder-admind` ships ([`XML`]); a test compares what is served and
//!   what the client calls with it (AD7).

mod client;
mod serve;

pub use client::{BusSignals, Client};
pub use serve::{Served, serve};

pub const BUS_NAME: &str = "dev.alderlinux.Admin1";
pub const OBJECT_PATH: &str = "/dev/alderlinux/Admin1";
pub const INTERFACE: &str = "dev.alderlinux.Admin1";
pub const ERROR_PREFIX: &str = "dev.alderlinux.Admin1.Error.";

/// The interface, as `alder-admind` installs it.
pub const XML: &str = include_str!("../../../services/alder-admind/data/dev.alderlinux.Admin1.xml");

/// Every call the client makes: method, signature of the in arguments, signature of the out.
pub const CALLS: &[(&str, &str, &str)] = &[("SignalProcess", "uts", "b")];

/// How long a call may take: a person may be typing a password.
pub(crate) const TIMEOUT_MS: i32 = 600_000;
