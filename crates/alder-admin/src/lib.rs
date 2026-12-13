//! The privileged helper's contract and logic: no bus, no root, no filesystem.
//!
//! `dev.alderlinux.Admin1` writes one regular file strictly below `/etc` and signals one process,
//! for a caller who has been authorised by polkit. This crate holds everything about that which
//! can be tested without either: the path rule, the answers, and the procedures, over ports. The
//! real tree and process table, polkit and the bus are `alder-admind` and `alder-admin-client`.
//! Stated in the [Editor RFC](../../docs/rfcs/2026-12-12-alder-editor.md#the-helper-devalderlinuxadmin1).
//!
//! # Public API
//!
//! - [`admit`] and [`EtcPath`] (AD1); [`Hash`] and [`Expected`]; [`Refusal`], [`AdminError`],
//!   [`SignalKind`], [`Caller`], [`read_bounded`], [`MAX_BYTES`].
//! - [`authority`]: the port [`Authority`], the sealed [`Action`]s and the token [`Granted`] that
//!   only [`authorise`] makes (AD3).
//! - [`Tree`] with [`MemTree`] (cut after any call), and [`write_file`] (AD2, AD4, AD5).
//! - [`Processes`] with [`MemProcesses`], [`precheck`] and [`deliver`] (AD6).
//! - [`Backend`] (the service's side, with a caller) and [`Admin`] (the client's), [`Service`]
//!   which is the former over the ports, and [`FakeAdmin`].
//!
//! No `unwrap`, `expect`, panicking index or unchecked arithmetic.

mod authority;
pub mod conformance;
mod hash;
mod path;
mod port;
mod process;
mod service;
mod tree;
mod types;
mod write;

pub use authority::{
    Action, Authority, EndProcess, FakeAuthority, Granted, Verdict, WriteFile, authorise,
};
pub use hash::{Expected, Hash};
pub use path::{EtcPath, admit};
pub use port::{Admin, FakeAdmin, MemProcesses};
pub use process::{ProcInfo, Processes, deliver, parse_stat, precheck};
pub use service::{Backend, Event, Journal, MemJournal, Service, display_safe};
pub use tree::{MemTree, Meta, Node, Stat, TempId, Tree, TreeError};
pub use types::{AdminError, Caller, MAX_BYTES, Refusal, SignalKind, read_bounded};
pub use write::{Written, write_file};

#[cfg(test)]
mod tests;
