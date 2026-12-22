//! The ports, and the in-memory fakes that tests and app fixtures script.

use crate::machine::{CgroupCpusets, ProcessDetails, ProcessFolders};
use crate::{CgroupSnapshot, ProcError, ProcRecord, ProcSnapshot, ProcessRef};

/// A signal the End machine asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// `SIGTERM`: please quit.
    Terminate,
    /// `SIGKILL`.
    Kill,
}

/// What [`Signals::send`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    /// The signal was sent to the process the [`ProcessRef`] names.
    Sent,
    /// There is no such process any more, or the pid now belongs to a process with another start
    /// time (PS2). Nothing was sent.
    Gone,
}

/// Sends signals to processes. The only way to affect a process from this crate.
pub trait Signals {
    /// Sends `signal` to `process` if, and only if, the pid still names the process that started
    /// at `process.start`: the adapter binds delivery to the opened process and checks the start time
    /// against it, so a reused pid cannot be reached.
    fn send(&mut self, process: ProcessRef, signal: Signal) -> Result<Delivery, ProcError>;
}

/// A fake [`Signals`] over a scripted [`ProcSnapshot`]: it records what would have been sent,
/// and sends nothing to a process the snapshot does not contain with that start time.
#[derive(Clone, Debug)]
pub struct MemSignals {
    alive: ProcSnapshot,
    sent: Vec<(ProcessRef, Signal)>,
}

impl MemSignals {
    pub fn new(alive: ProcSnapshot) -> Self {
        Self {
            alive,
            sent: Vec::new(),
        }
    }

    /// What was sent, in order.
    pub fn sent(&self) -> &[(ProcessRef, Signal)] {
        &self.sent
    }
}

impl Signals for MemSignals {
    fn send(&mut self, process: ProcessRef, signal: Signal) -> Result<Delivery, ProcError> {
        if self.alive.lookup(process).is_some() {
            self.sent.push((process, signal));
            Ok(Delivery::Sent)
        } else {
            Ok(Delivery::Gone)
        }
    }
}

/// Reads the processes. The adapter (`alder-procfs`, #319) walks `/proc`.
pub trait Procs {
    /// Every process now. Each call is a fresh reading.
    fn snapshot(&mut self) -> Result<ProcSnapshot, ProcError>;

    /// The process `process` names, now. A pid that is running with another start time is a
    /// different process and yields `Ok(None)` (PS2); so does a pid that has gone.
    fn find(&mut self, process: ProcessRef) -> Result<Option<ProcRecord>, ProcError> {
        Ok(self.snapshot()?.lookup(process).cloned())
    }

    /// Owner and thread count of the processes, keyed by process. By default nothing is known
    /// (an empty map); a process missing from it has no known owner, never owner zero.
    fn details(&mut self) -> Result<ProcessDetails, ProcError> {
        Ok(ProcessDetails::new())
    }

    /// The folder each process is in. By default nothing is known; a process missing from the map
    /// has no readable folder (another user's, or gone).
    fn folders(&mut self) -> Result<ProcessFolders, ProcError> {
        Ok(ProcessFolders::new())
    }
}

/// Reads cgroup accounting.
pub trait Cgroups {
    /// The cgroups of interest now. Each call is a fresh reading.
    fn snapshot(&mut self) -> Result<CgroupSnapshot, ProcError>;

    /// The cores each cgroup may use (`cpuset.cpus.effective`), where known. By default nothing
    /// is known; a cgroup missing from the map has no known limit on cores.
    fn cpusets(&mut self) -> Result<CgroupCpusets, ProcError> {
        Ok(CgroupCpusets::new())
    }
}

/// A scripted [`Procs`]: each call returns the next snapshot; after the last, the last again.
/// With nothing scripted it is [`ProcError::Unavailable`]. [`fail_next`](MemProcs::fail_next)
/// makes the next call fail once, without using up a snapshot.
#[derive(Clone, Debug, Default)]
pub struct MemProcs {
    script: Vec<ProcSnapshot>,
    next: usize,
    failure: Option<ProcError>,
    details: ProcessDetails,
    folders: ProcessFolders,
}

impl MemProcs {
    pub fn new(snapshot: ProcSnapshot) -> Self {
        Self::scripted(vec![snapshot])
    }

    pub fn scripted(script: Vec<ProcSnapshot>) -> Self {
        Self {
            script,
            next: 0,
            failure: None,
            details: ProcessDetails::new(),
            folders: ProcessFolders::new(),
        }
    }

    /// Appends a snapshot to the script.
    pub fn push(&mut self, snapshot: ProcSnapshot) {
        self.script.push(snapshot);
    }

    /// What [`Procs::details`] returns.
    pub fn set_details(&mut self, details: ProcessDetails) {
        self.details = details;
    }

    /// What [`Procs::folders`] returns.
    pub fn set_folders(&mut self, folders: ProcessFolders) {
        self.folders = folders;
    }

    pub fn fail_next(&mut self, error: ProcError) {
        self.failure = Some(error);
    }
}

pub(crate) fn advance<T: Clone>(script: &[T], next: &mut usize) -> Option<T> {
    let item = script.get(*next).or_else(|| script.last())?.clone();
    *next = next.saturating_add(1);
    Some(item)
}

impl Procs for MemProcs {
    fn snapshot(&mut self) -> Result<ProcSnapshot, ProcError> {
        if let Some(e) = self.failure.take() {
            return Err(e);
        }
        advance(&self.script, &mut self.next).ok_or(ProcError::Unavailable)
    }

    fn details(&mut self) -> Result<ProcessDetails, ProcError> {
        Ok(self.details.clone())
    }

    fn folders(&mut self) -> Result<ProcessFolders, ProcError> {
        Ok(self.folders.clone())
    }
}

/// A scripted [`Cgroups`], like [`MemProcs`].
#[derive(Clone, Debug, Default)]
pub struct MemCgroups {
    script: Vec<CgroupSnapshot>,
    next: usize,
    failure: Option<ProcError>,
    cpusets: CgroupCpusets,
}

impl MemCgroups {
    pub fn new(snapshot: CgroupSnapshot) -> Self {
        Self::scripted(vec![snapshot])
    }

    pub fn scripted(script: Vec<CgroupSnapshot>) -> Self {
        Self {
            script,
            next: 0,
            failure: None,
            cpusets: CgroupCpusets::new(),
        }
    }

    pub fn push(&mut self, snapshot: CgroupSnapshot) {
        self.script.push(snapshot);
    }

    /// What [`Cgroups::cpusets`] returns.
    pub fn set_cpusets(&mut self, cpusets: CgroupCpusets) {
        self.cpusets = cpusets;
    }

    pub fn fail_next(&mut self, error: ProcError) {
        self.failure = Some(error);
    }
}

impl Cgroups for MemCgroups {
    fn snapshot(&mut self) -> Result<CgroupSnapshot, ProcError> {
        if let Some(e) = self.failure.take() {
            return Err(e);
        }
        advance(&self.script, &mut self.next).ok_or(ProcError::Unavailable)
    }

    fn cpusets(&mut self) -> Result<CgroupCpusets, ProcError> {
        Ok(self.cpusets.clone())
    }
}
