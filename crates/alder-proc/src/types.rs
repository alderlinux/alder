//! The nominal types: process identity, cgroup paths, quantities and the typed error.

use std::fmt;

/// A process id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Pid(u32);

impl Pid {
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// When a process started, in the kernel's clock ticks since boot (`starttime` in
/// `/proc/<pid>/stat`). With the pid it identifies one process for ever: a reused pid has a
/// different start time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StartTime(u64);

impl StartTime {
    pub const fn new(ticks: u64) -> Self {
        Self(ticks)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// A process: its pid and when it started. A signal, an End request and a lookup name a process
/// this way, so a pid that was reused names nothing (PS2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProcessRef {
    pub pid: Pid,
    pub start: StartTime,
}

impl ProcessRef {
    pub const fn new(pid: Pid, start: StartTime) -> Self {
        Self { pid, start }
    }
}

/// A process's command (its name or command line), for display.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Command(String);

impl Command {
    pub fn new(text: &str) -> Self {
        Self(text.to_owned())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An app, by its desktop-file id (`org.gnome.Nautilus`). Replaced by `alder-domain`'s `AppId`
/// when that crate lands.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AppKey(String);

impl AppKey {
    pub fn new(id: &str) -> Self {
        Self(id.to_owned())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A grove, by the id Groves assigns. Replaced by Groves' `GroveId` when the Groves port lands
/// (#436); this crate never talks to Groves, the caller passes the groves' cgroups in.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GroveKey(String);

impl GroveKey {
    pub fn new(id: &str) -> Self {
        Self(id.to_owned())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Why a cgroup path was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CgroupPathError {
    Empty,
    NotAbsolute,
    EmptySegment,
    HasNul,
}

/// A cgroup v2 path, relative to the cgroup mount: `/user.slice/user-1000.slice/...`. `/` is the
/// root cgroup.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CgroupPath(Vec<String>);

impl CgroupPath {
    pub fn root() -> Self {
        Self(Vec::new())
    }

    /// Parses `/a/b` (a trailing `/` is allowed).
    pub fn parse(text: &str) -> Result<Self, CgroupPathError> {
        if text.is_empty() {
            return Err(CgroupPathError::Empty);
        }
        let Some(rest) = text.strip_prefix('/') else {
            return Err(CgroupPathError::NotAbsolute);
        };
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        if rest.is_empty() {
            return Ok(Self::root());
        }
        let mut segments = Vec::new();
        for segment in rest.split('/') {
            if segment.is_empty() {
                return Err(CgroupPathError::EmptySegment);
            }
            if segment.contains('\0') {
                return Err(CgroupPathError::HasNul);
            }
            segments.push(segment.to_owned());
        }
        Ok(Self(segments))
    }

    pub fn segments(&self) -> &[String] {
        &self.0
    }

    pub fn depth(&self) -> usize {
        self.0.len()
    }

    /// The last segment (the unit name); `None` for the root.
    pub fn leaf(&self) -> Option<&str> {
        self.0.last().map(String::as_str)
    }

    /// Whether `self` is `other` or lies below it, segment by segment.
    pub fn starts_with(&self, other: &CgroupPath) -> bool {
        self.0.starts_with(&other.0)
    }
}

impl fmt::Display for CgroupPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str("/");
        }
        for s in &self.0 {
            write!(f, "/{s}")?;
        }
        Ok(())
    }
}

macro_rules! quantity {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(u64);
        impl $name {
            pub const fn new(raw: u64) -> Self {
                Self(raw)
            }
            pub const fn get(self) -> u64 {
                self.0
            }
            pub fn checked_add(self, other: Self) -> Option<Self> {
                self.0.checked_add(other.0).map(Self)
            }
            pub fn saturating_sub(self, other: Self) -> Self {
                Self(self.0.saturating_sub(other.0))
            }
        }
    };
}

quantity!(
    /// A number of bytes (memory, or a data counter).
    Bytes
);
quantity!(
    /// CPU time consumed, in microseconds.
    CpuMicros
);
quantity!(
    /// Milliseconds on the caller's logical clock: the time a snapshot was taken, an elapsed
    /// time. Replaced by `alder-domain`'s `Millis` when that crate lands.
    Millis
);
quantity!(
    /// Bytes per second.
    BytesPerSec
);
quantity!(
    /// CPU load in hundredths of a percent of one core: 100.00 % (one core fully busy) is 10 000.
    /// A process on four cores can exceed it.
    CpuLoad
);

/// Why a call failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProcError {
    /// Two records in a snapshot name the same process.
    DuplicateProcess(ProcessRef),
    /// A sum or a product did not fit.
    Overflow,
    /// A rate over no elapsed time.
    ZeroElapsed,
    /// A file the adapter reads was not in the format the kernel documents (the adapter keeps the
    /// detail; this crate carries only the fact).
    Malformed,
    /// The adapter could not read (no `/proc`, permission); also what an empty script says.
    Unavailable,
}

impl fmt::Display for ProcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProcError::DuplicateProcess(p) => {
                write!(f, "process {} listed twice", p.pid.get())
            }
            ProcError::Overflow => f.write_str("arithmetic overflow"),
            ProcError::ZeroElapsed => f.write_str("no time elapsed between snapshots"),
            ProcError::Malformed => f.write_str("unexpected format in process information"),
            ProcError::Unavailable => f.write_str("process information unavailable"),
        }
    }
}

impl std::error::Error for ProcError {}
