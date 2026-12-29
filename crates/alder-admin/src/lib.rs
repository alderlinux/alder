//! The privileged helper's contract and logic: no bus, no root, no filesystem.
//!
//! `dev.alderlinux.Admin1` signals one process for a caller who has been authorised by polkit.
//! This crate holds everything about that which can be tested without either: the answers, the
//! refusals, and the signalling procedure, over ports. The real process table, polkit and the bus
//! are `alder-admind` and `alder-admin-client`.
//!
//! # Public API
//!
//! - [`Refusal`], [`AdminError`], [`SignalKind`], [`Caller`].
//! - [`authority`]: the ports [`Authority`] and [`AsyncAuthority`], the sealed [`Action`]
//!   ([`EndProcess`]) and the token [`Granted`] that only [`authorise`] / [`authorise_async`]
//!   make (AD3).
//! - [`Processes`] with [`MemProcesses`], [`precheck`] and [`deliver`] (AD6).
//! - [`Backend`] and [`AsyncBackend`] (the service's side, with a caller), [`Admin`] (the
//!   client's), [`Service`] and [`AsyncService`], and [`FakeAdmin`].
//!
//! No `unwrap`, `expect`, panicking index or unchecked arithmetic.

mod authority;
pub mod conformance;
mod port;
mod process;
mod service;
mod types;

pub use authority::{
    Action, AsyncAuthority, AuthFuture, Authority, EndProcess, FakeAuthority, Granted, Verdict,
    authorise, authorise_async,
};
pub use port::{Admin, FakeAdmin, MemProcesses};
pub use process::{ProcInfo, Processes, deliver, parse_stat, precheck};
pub use service::{
    AsyncBackend, AsyncService, Backend, Event, Journal, MemJournal, PendingSignal, Service,
    SignalFuture, SignalPrepared, display_safe,
};
pub use types::{AdminError, Caller, Refusal, SignalKind};

#[cfg(test)]
mod tests;
