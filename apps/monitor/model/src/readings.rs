//! One coherent sample, plus the earlier counters needed to measure work.
//! A missing sensor or earlier snapshot is not a zero reading.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use alder_domain::{Millis, Timestamp};
use alder_proc::machine::{Megahertz, MemoryReading, Millidegrees, Milliwatts};
use alder_proc::{
    AppKey, Bytes, BytesPerSec, CgroupPath, CgroupSnapshot, Command, ProcSnapshot, ProcessRef,
};
use alder_view::{AppIconName, Dye, IconName, Monogram, Permille, Text};

/// Inputs to one Overview, supplied by fixtures or by the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Readings {
    /// Owners and threads, by process.
    pub details: alder_proc::machine::ProcessDetails,
    /// Optional UID-to-username mapping supplied by the edge, never guessed.
    pub owner_names: BTreeMap<alder_proc::machine::Uid, Text>,
    /// Searched, never shown unless a search matched it.
    pub folders: alder_proc::machine::ProcessFolders,
    /// Monitor's own user, where known.
    pub viewer: Option<alder_proc::machine::Uid>,
    /// Host load and recent samples.
    pub processor: Processor,
    /// Machine-wide totals, not sums of process memory.
    pub memory: MemoryReading,
    /// Window-local minute history of machine memory and its split.
    pub memory_minute: crate::memory::MemoryMinute,
    /// The session GPU, only if its use is readable.
    pub graphics: Option<Graphics>,
    /// The active interface, if known.
    pub network: Option<Network>,
    /// Each connection's transfers, for the Network page.
    pub links: Vec<crate::network::Traffic>,
    /// Drive figures, when available.
    pub storage: Option<Storage>,
    /// Writing and reading apart, for the Storage page.
    pub disk: crate::storage::Transfers,
    /// Mounted drives, the one with the user's files first.
    pub drives: Vec<crate::storage::Drive>,
    /// Absent on a desktop without a battery.
    pub battery: Option<Battery>,
    /// Metered draw, independently of battery presence.
    pub draw: Option<Draw>,
    /// Window-local minute history of measured power draw in milliwatts.
    pub draw_history: Vec<Milliwatts>,
    /// Active and offered power profiles from `power-profiles-daemon`.
    pub power_profile: Option<crate::power::PowerProfileSnapshot>,
    /// Installed OS release for the sidebar footer.
    pub release: Option<Text>,
    /// Number of startup entries, if known.
    pub startup_apps: Option<u32>,
    /// Running apps by desktop identity.
    pub apps: BTreeMap<AppKey, App>,
    /// Identities and limits from the same Groves lookup.
    pub groves: crate::Directory,
    /// Optional task descriptions and glyphs from the source, not guessed from argv.
    pub tasks: BTreeMap<ProcessRef, (IconName, Text)>,
    /// Processes at the end of the sampling interval.
    pub processes: ProcSnapshot,
    /// Earlier process counters, matched by PID and start time.
    pub previous_processes: Option<ProcSnapshot>,
    /// Current kernel accounting for app scopes and grove containers.
    pub cgroups: CgroupSnapshot,
    /// Earlier cgroup counters, matched by path.
    pub previous_cgroups: Option<CgroupSnapshot>,
    /// Positive evidence of quiet, not inferred from a lack of samples.
    pub quiet: bool,
    /// Wall-clock instant for ages, never read by the model.
    pub now: Timestamp,
    /// Common axes of the small, comparative bars in “Using the most”.
    pub row_scale: RowScale,
}

/// Values that fill an entire comparison bar, not resource limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowScale {
    /// Fraction of the whole machine.
    pub processor: Permille,
    /// Resident bytes.
    pub memory: Bytes,
}

/// Host processor facts and a whole-machine usage trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Processor {
    /// Measured groups, cores and optional detail for the Processor page.
    pub minute: crate::processor::ProcessorMinute,
    /// Short model name in the sidebar.
    pub name: Option<Text>,
    /// Logical core count, also the denominator for group shares.
    pub cores: NonZeroU32,
    /// Fraction of the whole host, not one core.
    pub busy: Option<Permille>,
    /// Current speed, when measured.
    pub speed: Option<Megahertz>,
    /// Package sensor reading.
    pub temperature: Option<Millidegrees>,
    /// Time since boot.
    pub uptime: Option<Millis>,
    /// As for graphics and network: fractions of the chart axis, oldest first.
    pub history: Vec<Permille>,
}

/// A GPU for which a usage figure is available.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Graphics {
    /// Device or driver name.
    pub name: Text,
    /// Kernel driver name (e.g. `amdgpu`, `i915`, `xe`), when known.
    pub driver: Option<Text>,
    /// Optional kernel version string when sourced.
    pub kernel: Option<Text>,
    /// Fraction of engine capacity.
    pub busy: Permille,
    /// Graphics sensor reading.
    pub temperature: Option<Millidegrees>,
    /// Current GPU clock speed, when reported.
    pub speed: Option<Megahertz>,
    /// Maximum GPU clock speed, when reported.
    pub max_speed: Option<Megahertz>,
    /// Video memory in use.
    pub memory_used: Option<Bytes>,
    /// Absent if the driver reports only use.
    pub memory_total: Option<Bytes>,
    /// Positive evidence that video memory is shared with system RAM.
    pub memory_shared: bool,
    /// Recent use, oldest first.
    pub history: Vec<Permille>,
    /// Video memory share of `memory_total`, populated ONLY when `memory_total` is present.
    pub memory_history: Vec<Permille>,
    /// Deduplicated per-client DRM usage and memory.
    pub clients: Vec<crate::graphics::GraphicsClientRate>,
    /// Optional per-client descriptions supplied by fixtures (never guessed on live machines).
    pub client_notes: BTreeMap<crate::graphics::GraphicsUserKind, Text>,
}

/// The connection and its independently measured directions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    /// Connection type, such as Wi-Fi.
    pub connection: Option<Text>,
    /// Network name, not necessarily the interface name.
    pub name: Option<Text>,
    /// Receive rate.
    pub down: Option<BytesPerSec>,
    /// Send rate.
    pub up: Option<BytesPerSec>,
    /// Receive samples as fractions of the chart axis.
    pub down_history: Vec<Permille>,
    /// Send samples on the same axis.
    pub up_history: Vec<Permille>,
}

/// Independent activity and volume readings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Storage {
    /// Current transfer rate.
    pub activity: Option<BytesPerSec>,
    /// Used and total bytes, in that order.
    pub capacity: Option<(Bytes, Bytes)>,
}

/// Battery charge state reported by UPower.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BatteryState {
    /// Running on battery power.
    #[default]
    OnBattery,
    /// Connected to power and charging.
    Charging,
    /// Connected to power, not charging (e.g. held at a charge threshold).
    PluggedIn,
    /// Battery is full.
    Full,
    /// State was not reported.
    Unknown,
}

/// Display battery readings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    /// Charge as a fraction of capacity.
    pub level: Permille,
    /// Current charging/discharging state.
    pub state: BatteryState,
    /// Estimated time remaining (discharging) or until full (charging).
    pub left: Option<Millis>,
    /// Capacity against design, when UPower reports it.
    pub health: Option<Permille>,
    /// Firmware charge end threshold, when reported (never a schedule).
    pub charge_limit: Option<Permille>,
}

/// Measured power reading, formatted through [`alder_domain::quantity::power`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Draw {
    /// Measured power, not estimated from load.
    pub power: Milliwatts,
}

impl Draw {
    /// Formatted electrical power via the shared quantity formatter.
    #[must_use]
    pub fn text(self) -> alder_domain::quantity::PowerText {
        alder_domain::quantity::power(alder_domain::Power::from_milliwatts(self.power.get()))
    }
}

/// Metadata for one app, even if launched more than once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// Distinct systemd scopes attributed to this app.
    pub scopes: BTreeSet<CgroupPath>,
    /// Display name, not a process name.
    pub name: Text,
    /// Kit artwork for the design fixtures.
    pub icon: Option<AppIconName>,
    /// Desktop-entry names can contain dots and capitals, unlike kit icons.
    pub desktop_icon: Option<alder_apps::IconName>,
    /// Known window count.
    pub windows: Option<u32>,
    /// Known tab count.
    pub tabs: Option<u32>,
}

/// Thousandths of a core, as reported by Groves. No limit is `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MilliCores(pub NonZeroU32);

/// A running container as identified by Groves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grove {
    /// Root of the container subtree.
    pub cgroup: CgroupPath,
    /// Letter on its distribution tile.
    pub monogram: Monogram,
    /// Colour role of that tile.
    pub dye: Dye,
    /// Quota from Groves, absent for an unlimited grove.
    pub processor_limit: Option<MilliCores>,
    /// Cap reported by Groves, not an inferred host capacity.
    pub memory_limit: Option<Bytes>,
    /// Evidence about the job in this grove.
    pub activity: Activity,
}

/// Activity reported independently of processor use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Activity {
    /// No claim about the job.
    Unknown,
    /// The grove was reported idle.
    Idle,
    /// A known build command, tied to this exact process, not just its pid.
    Build {
        /// The initiating process.
        process: ProcessRef,
        /// The full invocation for the headline.
        command: Command,
        /// When the command began.
        started: Timestamp,
    },
}
