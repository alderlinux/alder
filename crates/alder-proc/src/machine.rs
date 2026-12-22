//! Whole-machine readings for Monitor: the port [`Machine`], its fake [`MemMachine`], the
//! reading's types and the pure functions that turn two readings into figures (#750).
//!
//! **MN2: a source that gave nothing is absent, never zero.** Every reading whose source may be
//! missing is an `Option` or an empty list, and no type here has a "zero means unknown" value.
//! The sensor range is part of the type: a temperature outside -40 to 150 degrees Celsius cannot
//! be constructed.
//!
//! Everything here is additive to the rest of the crate. Per-process detail (owner, threads) and
//! per-cgroup detail (the cores a cgroup may use) come as lists keyed by [`ProcessRef`] and
//! [`CgroupPath`], from [`Procs::details`] and [`Cgroups::cpusets`], which by default know
//! nothing.

use std::collections::BTreeMap;

use crate::ports::advance;
use crate::rates::per_second;
use crate::{Bytes, BytesPerSec, CgroupPath, CpuLoad, Millis, ProcError, ProcSnapshot, ProcessRef};

macro_rules! count {
    ($(#[$m:meta])* $name:ident($inner:ty)) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name($inner);
        impl $name {
            pub const fn new(raw: $inner) -> Self {
                Self(raw)
            }
            pub const fn get(self) -> $inner {
                self.0
            }
        }
    };
}

count!(
    /// Kernel clock ticks of processor time.
    Ticks(u64)
);
count!(
    /// A frequency in megahertz.
    Megahertz(u32)
);
count!(
    /// Power in milliwatts.
    Milliwatts(u64)
);
count!(
    /// Time in nanoseconds (a graphics engine's busy time, or the time it was measured over).
    Nanos(u64)
);
count!(
    /// A user id: the owner of a process.
    Uid(u32)
);

/// Time one processor core (or the whole machine) has spent, as the kernel counts it: `busy` is
/// every state except idle and waiting for input or output, `total` is all of them. Both only
/// grow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CoreTime {
    pub busy: Ticks,
    pub total: Ticks,
}

/// The processor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessorReading {
    /// The whole machine (`cpu` in `/proc/stat`).
    pub total: CoreTime,
    /// Each core, by index.
    pub cores: Vec<CoreTime>,
    /// The current speed, if the machine reports one (a virtual machine does not).
    pub speed: Option<Megahertz>,
    /// The highest speed, if reported.
    pub max_speed: Option<Megahertz>,
    /// Time since boot, if read.
    pub uptime: Option<Millis>,
}

/// Memory pressure: what the kernel says about tasks stalled on memory. `Pressure::None` is "the
/// file was read and reports none"; the reading's `Option` being `None` is "not read".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressure {
    /// Read, and none.
    None,
    /// Read: the share of the last ten seconds some task was stalled, in hundredths of a percent.
    Some(CpuLoad),
}

/// Compressed swap (zram): what is stored in it and what that takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zram {
    pub stored: Bytes,
    pub compressed: Bytes,
}

/// Swap in total and free.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swap {
    pub total: Bytes,
    pub free: Bytes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryReading {
    pub total: Bytes,
    pub available: Bytes,
    /// Cache that can be freed.
    pub cache: Bytes,
    pub swap: Option<Swap>,
    pub zram: Option<Zram>,
    pub pressure: Option<Pressure>,
}

/// Bytes the whole machine has read and written (counters).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StorageReading {
    pub read: Bytes,
    pub written: Bytes,
}

/// One network interface's counters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetInterface {
    pub name: String,
    pub received: Bytes,
    pub sent: Bytes,
}

/// A temperature in millidegrees Celsius, between -40 and 150 degrees inclusive. Outside that a
/// sensor is broken and gives no reading, so such a value cannot be constructed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Millidegrees(i32);

impl Millidegrees {
    pub const MIN: i32 = -40_000;
    pub const MAX: i32 = 150_000;

    pub const fn new(raw: i32) -> Option<Self> {
        if raw >= Self::MIN && raw <= Self::MAX {
            Some(Self(raw))
        } else {
            None
        }
    }

    pub const fn get(self) -> i32 {
        self.0
    }
}

/// Where a temperature was read: a closed set.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sensor {
    Processor,
    Graphics,
    /// A drive, by its device name (`nvme0`, `sda`).
    Drive(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Temperature {
    pub sensor: Sensor,
    pub value: Millidegrees,
}

/// A percentage from 0 to 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Percent(u8);

impl Percent {
    pub const fn new(raw: u8) -> Option<Self> {
        if raw <= 100 { Some(Self(raw)) } else { None }
    }
    pub const fn get(self) -> u8 {
        self.0
    }
}

/// How busy graphics is, in the one form the driver gives: engine time (a counter, compared
/// between two readings) or a percentage the driver computed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuUse {
    /// Time the engines were busy (summed), and the time that counter was taken over.
    EngineTime {
        busy: Nanos,
        elapsed: Nanos,
    },
    Percent(Percent),
}

/// One process drawing with the graphics: a client counted once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphicsClient {
    pub process: ProcessRef,
    /// Engine time this client has used (a counter).
    pub busy: Nanos,
    pub memory: Option<Bytes>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphicsReading {
    pub driver: String,
    pub device: Option<String>,
    pub usage: GpuUse,
    pub memory_used: Option<Bytes>,
    pub memory_total: Option<Bytes>,
    /// The memory is shared with the system (integrated graphics).
    pub memory_shared: bool,
    pub speed: Option<Megahertz>,
    pub clients: Vec<GraphicsClient>,
}

/// The whole machine at one instant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineReading {
    /// On the caller's logical clock.
    pub at: Millis,
    pub processor: ProcessorReading,
    pub memory: MemoryReading,
    pub storage: Option<StorageReading>,
    pub network: Vec<NetInterface>,
    pub temperatures: Vec<Temperature>,
    pub graphics: Option<GraphicsReading>,
    pub power: Option<Milliwatts>,
}

impl MachineReading {
    /// A reading with only what every Linux machine has; the rest absent.
    pub fn new(at: Millis, processor: ProcessorReading, memory: MemoryReading) -> Self {
        Self {
            at,
            processor,
            memory,
            storage: None,
            network: Vec::new(),
            temperatures: Vec::new(),
            graphics: None,
            power: None,
        }
    }
}

/// What the kernel says about a process beyond [`crate::ProcRecord`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessDetail {
    pub owner: Uid,
    pub threads: u32,
}

/// A set of processor cores, by index, sorted and without repeats.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoreSet(Vec<u32>);

impl CoreSet {
    pub fn new(mut cores: Vec<u32>) -> Self {
        cores.sort_unstable();
        cores.dedup();
        Self(cores)
    }
    pub fn cores(&self) -> &[u32] {
        &self.0
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Reads the whole machine. The adapter (`alder-procfs`, #751) reads `/proc` and `/sys`.
pub trait Machine {
    /// The machine now. Each call is a fresh reading.
    fn read(&mut self) -> Result<MachineReading, ProcError>;
}

/// A scripted [`Machine`], like [`crate::MemProcs`]: each call returns the next reading, after the
/// last the last again, [`ProcError::Unavailable`] when empty, and
/// [`fail_next`](MemMachine::fail_next) fails one call without using up a reading.
#[derive(Clone, Debug, Default)]
pub struct MemMachine {
    script: Vec<MachineReading>,
    next: usize,
    failure: Option<ProcError>,
}

impl MemMachine {
    pub fn new(reading: MachineReading) -> Self {
        Self::scripted(vec![reading])
    }

    pub fn scripted(script: Vec<MachineReading>) -> Self {
        Self {
            script,
            next: 0,
            failure: None,
        }
    }

    pub fn push(&mut self, reading: MachineReading) {
        self.script.push(reading);
    }

    pub fn fail_next(&mut self, error: ProcError) {
        self.failure = Some(error);
    }
}

impl Machine for MemMachine {
    fn read(&mut self) -> Result<MachineReading, ProcError> {
        if let Some(e) = self.failure.take() {
            return Err(e);
        }
        advance(&self.script, &mut self.next).ok_or(ProcError::Unavailable)
    }
}

/// Use between two readings of one core's (or the machine's) time, in hundredths of a percent of
/// that core (the machine: of the whole), at most 10 000. `None` if a counter went backwards
/// (the machine rebooted, or a core went away) or no time passed.
pub fn use_between(prev: CoreTime, next: CoreTime) -> Option<CpuLoad> {
    if next.busy < prev.busy || next.total < prev.total {
        return None;
    }
    let total = next.total.get().saturating_sub(prev.total.get());
    let busy = next.busy.get().saturating_sub(prev.busy.get()).min(total);
    let scaled = u128::from(busy).checked_mul(10_000)?;
    let value = scaled.checked_div(u128::from(total))?;
    u64::try_from(value).ok().map(CpuLoad::new)
}

/// Each core's use in `next`, by index: `None` where the core is not in `prev` or its counters
/// went backwards.
pub fn core_uses(prev: &ProcessorReading, next: &ProcessorReading) -> Vec<Option<CpuLoad>> {
    next.cores
        .iter()
        .enumerate()
        .map(|(i, n)| prev.cores.get(i).and_then(|p| use_between(*p, *n)))
        .collect()
}

/// The whole machine's use between two readings.
pub fn machine_use(prev: &ProcessorReading, next: &ProcessorReading) -> Option<CpuLoad> {
    use_between(prev.total, next.total)
}

/// What a network interface moved per second.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InterfaceRates {
    pub name: String,
    /// `None` if the counter went backwards: no rate, never a negative or huge one.
    pub received: Option<BytesPerSec>,
    pub sent: Option<BytesPerSec>,
}

/// What the whole machine's storage moved per second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskRates {
    pub read: Option<BytesPerSec>,
    pub written: Option<BytesPerSec>,
}

fn elapsed(prev: &MachineReading, next: &MachineReading) -> Result<Millis, ProcError> {
    let e = next.at.saturating_sub(prev.at);
    if e.get() == 0 {
        Err(ProcError::ZeroElapsed)
    } else {
        Ok(e)
    }
}

fn rate(prev: Bytes, next: Bytes, e: Millis) -> Result<Option<BytesPerSec>, ProcError> {
    if next < prev {
        return Ok(None);
    }
    per_second(next.get().saturating_sub(prev.get()), e).map(|v| Some(BytesPerSec::new(v)))
}

/// Rates for every interface in both readings, in `next`'s order. An interface that is new, or
/// gone, has none. [`ProcError::ZeroElapsed`] if the readings are not in time order.
pub fn network_rates(
    prev: &MachineReading,
    next: &MachineReading,
) -> Result<Vec<InterfaceRates>, ProcError> {
    let e = elapsed(prev, next)?;
    let mut out = Vec::new();
    for n in &next.network {
        if let Some(p) = prev.network.iter().find(|p| p.name == n.name) {
            out.push(InterfaceRates {
                name: n.name.clone(),
                received: rate(p.received, n.received, e)?,
                sent: rate(p.sent, n.sent, e)?,
            });
        }
    }
    Ok(out)
}

/// The whole machine's disk rates; `None` if either reading has no storage figure.
pub fn disk_rates(
    prev: &MachineReading,
    next: &MachineReading,
) -> Result<Option<DiskRates>, ProcError> {
    let e = elapsed(prev, next)?;
    let (Some(p), Some(n)) = (prev.storage, next.storage) else {
        return Ok(None);
    };
    Ok(Some(DiskRates {
        read: rate(p.read, n.read, e)?,
        written: rate(p.written, n.written, e)?,
    }))
}

/// Per-process detail, keyed by process, as [`Procs::details`] returns it.
pub type ProcessDetails = BTreeMap<ProcessRef, ProcessDetail>;

/// The folder each process is in now, where it may be read. A folder can name private things: it is
/// held in memory, never logged.
pub type ProcessFolders = BTreeMap<ProcessRef, std::path::PathBuf>;
/// Per-cgroup cores, keyed by path, as [`Cgroups::cpusets`] returns it.
pub type CgroupCpusets = BTreeMap<CgroupPath, CoreSet>;

/// Checks a graphics reading's clients against the process snapshot of the same instant: a client
/// may name a process the snapshot lacks (it may have exited), but never a pid that the snapshot
/// holds with another start time.
pub fn clients_agree(graphics: &GraphicsReading, procs: &ProcSnapshot) -> bool {
    graphics.clients.iter().all(|c| {
        let same_pid = procs
            .records()
            .iter()
            .filter(|r| r.process.pid == c.process.pid)
            .collect::<Vec<_>>();
        same_pid.is_empty() || same_pid.iter().any(|r| r.process == c.process)
    })
}
