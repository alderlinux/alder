//! `/proc` and cgroup v2 behind [`alder_proc`]'s ports.
//!
//! - [`ProcFs`] implements [`Procs`](alder_proc::Procs) and [`Signals`](alder_proc::Signals) over
//!   a `/proc` root;
//! - [`CgroupFs`] implements [`Cgroups`](alder_proc::Cgroups) over the cgroup v2 mount;
//! - [`parse`] holds the parsers of the kernel's text, which never panic on any input.
//!
//! Both are built over a root directory so a test points them at a fixture tree; the same
//! conformance suite ([`alder_proc::conformance`]) that the in-memory fakes pass runs against
//! them.
//!
//! # Rules this adapter follows
//!
//! - A process that exits while it is being read is skipped, not an error. A file in an
//!   unexpected format is [`ProcError::Malformed`](alder_proc::ProcError::Malformed).
//! - A signal is sent only after the start time of the pid is read again and found equal to the
//!   one in the [`ProcessRef`](alder_proc::ProcessRef) (PS2). The window between that read and
//!   the `kill` is one syscall; closing it entirely needs `pidfd`, which is a later change.
//! - Nothing here needs privileges. `/proc/<pid>/io` of other users' processes is unreadable
//!   and reads as zero.
//!
//! # Named assumptions
//!
//! The suite cannot show these, and the adapter relies on them: the kernel's counters
//! (`utime`, `stime`, `usage_usec`, `read_bytes`) never decrease for a live process; `USER_HZ`
//! is 100 on every architecture Alder ships (set [`ProcFs::with_ticks_per_second`] otherwise);
//! `starttime` plus the pid identifies a process for the life of the boot; `VmRSS` is the
//! resident size the user means by "memory" (shared pages are counted in each process that maps
//! them, so the sum over processes can exceed the machine's memory; cgroup accounting does not);
//! per-process network counters do not exist in `/proc`, so they read as zero.

mod cgroupfs;
pub mod parse;
mod procfs;

pub use cgroupfs::CgroupFs;
pub use procfs::ProcFs;
