//! The real effects behind `alder-admin`'s ports: processes through a `pidfd` ([`RealProcs`]),
//! asynchronous polkit authorisation through the system bus ([`Polkit`]) and the journal
//! ([`TracingJournal`]). This code runs as root and starts no process.

mod journal;
mod polkit;
mod procs;

pub use journal::TracingJournal;
pub use polkit::Polkit;
pub use procs::RealProcs;
