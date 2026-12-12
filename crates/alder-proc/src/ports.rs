//! The ports, and the in-memory fakes that tests and app fixtures script.

use crate::{CgroupSnapshot, ProcError, ProcRecord, ProcSnapshot, ProcessRef};

/// Reads the processes. The adapter (`alder-procfs`, #319) walks `/proc`.
pub trait Procs {
    /// Every process now. Each call is a fresh reading.
    fn snapshot(&mut self) -> Result<ProcSnapshot, ProcError>;

    /// The process `process` names, now. A pid that is running with another start time is a
    /// different process and yields `Ok(None)` (PS2); so does a pid that has gone.
    fn find(&mut self, process: ProcessRef) -> Result<Option<ProcRecord>, ProcError> {
        Ok(self.snapshot()?.lookup(process).cloned())
    }
}

/// Reads cgroup accounting.
pub trait Cgroups {
    /// The cgroups of interest now. Each call is a fresh reading.
    fn snapshot(&mut self) -> Result<CgroupSnapshot, ProcError>;
}

/// A scripted [`Procs`]: each call returns the next snapshot; after the last, the last again.
/// With nothing scripted it is [`ProcError::Unavailable`]. [`fail_next`](MemProcs::fail_next)
/// makes the next call fail once, without using up a snapshot.
#[derive(Clone, Debug, Default)]
pub struct MemProcs {
    script: Vec<ProcSnapshot>,
    next: usize,
    failure: Option<ProcError>,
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
        }
    }

    /// Appends a snapshot to the script.
    pub fn push(&mut self, snapshot: ProcSnapshot) {
        self.script.push(snapshot);
    }

    pub fn fail_next(&mut self, error: ProcError) {
        self.failure = Some(error);
    }
}

fn advance<T: Clone>(script: &[T], next: &mut usize) -> Option<T> {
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
}

/// A scripted [`Cgroups`], like [`MemProcs`].
#[derive(Clone, Debug, Default)]
pub struct MemCgroups {
    script: Vec<CgroupSnapshot>,
    next: usize,
    failure: Option<ProcError>,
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
        }
    }

    pub fn push(&mut self, snapshot: CgroupSnapshot) {
        self.script.push(snapshot);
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
}
