//! The real effects behind `alder-admin`'s ports: a tree below a directory opened once and
//! reached only through `openat2` with `RESOLVE_NO_SYMLINKS` and `RESOLVE_BENEATH` ([`RealTree`]),
//! processes through a `pidfd` ([`RealProcs`]), polkit through the system bus ([`Polkit`]) and the
//! journal ([`TracingJournal`]). This code runs as root and starts no process.

mod journal;
mod polkit;
mod procs;
mod tree;

pub use journal::TracingJournal;
pub use polkit::Polkit;
pub use procs::RealProcs;
pub use tree::RealTree;
