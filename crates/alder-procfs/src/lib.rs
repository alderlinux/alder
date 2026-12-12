//! `/proc` and cgroup v2 behind [`alder_proc`]'s ports.
//!
//! - [`ProcFs`] implements [`Procs`](alder_proc::Procs) and [`Signals`](alder_proc::Signals) over
//!   a `/proc` root;
//! - [`CgroupFs`] implements [`Cgroups`](alder_proc::Cgroups) over the cgroup v2 mount;
//! - [`MachineFs`] implements [`Machine`](alder_proc::machine::Machine) over `/proc` and `/sys`, and
//!   [`ProcFs`] and [`CgroupFs`] give the per-process owner and threads and the per-cgroup cores
//!   (`cpuset.cpus.effective`, only where the cpuset controller is enabled);
//! - [`parse`] and [`machine_parse`] hold the parsers of the kernel's text, which never panic on
//!   any input.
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
//!
//! # The whole machine: what [`MachineFs`] relies on
//!
//! Probed on the dev VM and on WSL2, see `docs/evidence/apps/monitor/sources.md`; the rest is from
//! the kernel's documentation and tested over fixture trees only.
//!
//! - A source that is missing is absent (`None`, an empty list), never zero. A file that exists
//!   but cannot be read or does not parse is absent too, and is logged once at `warn` with its
//!   path, and again only after it has been read successfully and failed again. A file that is
//!   simply not there (no cpufreq in a VM) is not logged: that is the normal state of a machine.
//!   `/proc/stat` and `/proc/meminfo` are the exceptions: without them the whole reading fails.
//! - Busy processor time is everything but `idle` and `iowait`; guest time is already inside `user`.
//! - Storage is the sum over the whole disks in `/sys/block`, leaving out `loop`, `ram`, `zram`,
//!   `dm-`, `md`, `sr`, `fd` and `nbd` so nothing is counted twice; sectors are 512 bytes.
//!   Loopback is left out of the network.
//! - The processor's speed is the mean of the cores' current speeds, the maximum the highest.
//! - The processor temperature is the first of hwmon `k10temp`, `coretemp` (the input labelled
//!   `Package`), `zenpower`, then a thermal zone of type `x86_pkg_temp`, then `acpitz`.
//!   Drives are hwmon `nvme` and `drivetemp`; graphics is hwmon `amdgpu`.
//! - Graphics exists only for a card whose PCI driver is `amdgpu`, `i915` or `xe`; the first
//!   such card is read. amdgpu's use is `gpu_busy_percent`; otherwise, and for Intel, it is the
//!   sum of the engine time of the clients the user may see, from DRM `fdinfo`. A client is
//!   counted once by its `drm-client-id` for its pid, however many descriptors it holds.
//!   Memory is shared for Intel and not claimed for amdgpu (unverified, see the evidence).
//! - Device names come from `/usr/share/hwdata/pci.ids` (Fedora's path).

mod cgroupfs;
pub mod machine_parse;
mod machinefs;
pub mod parse;
mod procfs;

pub use cgroupfs::CgroupFs;
pub use machinefs::MachineFs;
pub use procfs::ProcFs;
