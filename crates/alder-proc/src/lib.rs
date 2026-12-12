//! Processes and cgroups for Monitor and the shell: snapshots, attribution, rates and the ports.
//!
//! This is the contract Monitor's model builds against (#351, #354). It depends on no workspace
//! crate and no toolkit; reading `/proc` is `alder-procfs` (#319), and the series and the End
//! machine join this crate in #318. **A change to a signature below is a new issue.**
//!
//! # Public API
//!
//! - Identity: [`Pid`], [`StartTime`], [`ProcessRef`] (pid and start time, so a reused pid is a
//!   different process: PS2), [`Command`], [`CgroupPath`] (with [`CgroupPathError`]),
//!   [`AppKey`], [`GroveKey`].
//! - Quantities: [`Bytes`], [`CpuMicros`], [`Millis`], [`BytesPerSec`], [`CpuLoad`]
//!   (hundredths of a percent of one core), and [`Usage`].
//! - Snapshots: [`ProcSnapshot`] (built by [`ProcSnapshot::new`], looked up by
//!   [`ProcSnapshot::lookup`]) of [`ProcRecord`]s; [`CgroupSnapshot`] of [`CgroupRecord`]s.
//! - Attribution: [`attribute`]`(snapshot, apps, groves) -> `[`Groups`] of [`Group`]s keyed by
//!   [`GroupKey`] (`App`, `Grove`, `System`), from [`AppScope`]s and [`GroveCgroup`]s the caller
//!   passes in; [`app_from_unit`] reads the app from a systemd unit name (PS1).
//! - Rates: [`rates_between`], [`process_rates`], [`group_rates`] returning [`Rates`], computed
//!   from two snapshots (no clock is read).
//! - Ports and fakes: [`Procs`] with [`MemProcs`]; [`Cgroups`] with [`MemCgroups`]; [`Signals`]
//!   (`send(process, `[`Signal`]`) -> `[`Delivery`]) with [`MemSignals`]; [`conformance`], the
//!   suite every implementation passes; the one
//!   error enum [`ProcError`].
//!
//! - Series ([`series`]): [`series::Series`] (a fixed-capacity ring for a [`series::Range`]),
//!   [`series::StackedSeries`] (one aligned ring per group; `tick`, `stacked`, `to_view` giving
//!   `alder_view::Series` values from an [`series::Axis`] and a [`series::Legend`]).
//! - The End machine ([`end`], PS3 and PS4): [`end::step`], [`end::EndState`], [`end::EndEvent`],
//!   [`end::EndCommand`] (`Terminate` and `Kill`, both naming a [`ProcessRef`]),
//!   [`end::ForceQuitPermit`], [`end::offered`].
//!
//! - Whole machine ([`machine`], #750): the port [`machine::Machine`] with [`machine::MemMachine`],
//!   [`machine::MachineReading`] and its parts, the pure [`machine::use_between`],
//!   [`machine::core_uses`], [`machine::machine_use`], [`machine::network_rates`] and
//!   [`machine::disk_rates`]; [`Procs::details`] and [`Cgroups::cpusets`] (default: nothing
//!   known). An absent source is `None` or an empty list, never zero (MN2).
//!
//! # Groves
//!
//! A grove is a container's cgroup that the caller passes in. Its processes are attributed to it
//! by cgroup, wherever they run inside, and the [`Group`] lists them: a grove is never one
//! opaque number.
//!
//! No `unwrap`, `expect`, panicking index or unchecked arithmetic; no filesystem, clock,
//! environment or process access.

mod attribute;
pub mod conformance;
pub mod end;
pub mod machine;
mod ports;
mod rates;
pub mod series;
mod snapshot;
mod types;

pub use attribute::{AppScope, Group, GroupKey, Groups, GroveCgroup, app_from_unit, attribute};
pub use ports::{Cgroups, Delivery, MemCgroups, MemProcs, MemSignals, Procs, Signal, Signals};
pub use rates::{Rates, group_rates, process_rates, rates_between};
pub use snapshot::{CgroupRecord, CgroupSnapshot, ProcRecord, ProcSnapshot, Usage};
pub use types::{
    AppKey, Bytes, BytesPerSec, CgroupPath, CgroupPathError, Command, CpuLoad, CpuMicros, GroveKey,
    Millis, Pid, ProcError, ProcessRef, StartTime,
};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod machine_tests;
