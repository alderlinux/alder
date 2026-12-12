//! Plain-data snapshots of processes and cgroups.

use crate::{Bytes, CgroupPath, Command, CpuMicros, Millis, Pid, ProcError, ProcessRef};

/// What a process or a cgroup has used. `cpu`, `read`, `written`, `net_rx` and `net_tx` are
/// counters that only grow while the process lives; `memory` is a gauge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub cpu: CpuMicros,
    pub memory: Bytes,
    pub read: Bytes,
    pub written: Bytes,
    pub net_rx: Bytes,
    pub net_tx: Bytes,
}

impl Usage {
    pub const ZERO: Usage = Usage {
        cpu: CpuMicros::new(0),
        memory: Bytes::new(0),
        read: Bytes::new(0),
        written: Bytes::new(0),
        net_rx: Bytes::new(0),
        net_tx: Bytes::new(0),
    };

    /// The field-wise sum; `None` if any field overflows.
    pub fn checked_add(&self, other: &Usage) -> Option<Usage> {
        Some(Usage {
            cpu: self.cpu.checked_add(other.cpu)?,
            memory: self.memory.checked_add(other.memory)?,
            read: self.read.checked_add(other.read)?,
            written: self.written.checked_add(other.written)?,
            net_rx: self.net_rx.checked_add(other.net_rx)?,
            net_tx: self.net_tx.checked_add(other.net_tx)?,
        })
    }
}

/// One process in a snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcRecord {
    pub process: ProcessRef,
    pub parent: Option<Pid>,
    pub command: Command,
    pub cgroup: CgroupPath,
    pub usage: Usage,
}

/// Every process at one instant. Built only through [`ProcSnapshot::new`], so no process
/// appears twice, and ordered by [`ProcessRef`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcSnapshot {
    at: Millis,
    records: Vec<ProcRecord>,
}

impl ProcSnapshot {
    /// `at` is the time on the caller's logical clock when the snapshot was read.
    /// [`ProcError::DuplicateProcess`] if two records name the same process.
    pub fn new(at: Millis, mut records: Vec<ProcRecord>) -> Result<Self, ProcError> {
        records.sort_by_key(|r| r.process);
        for pair in records.windows(2) {
            if let [a, b] = pair
                && a.process == b.process
            {
                return Err(ProcError::DuplicateProcess(a.process));
            }
        }
        Ok(Self { at, records })
    }

    pub fn at(&self) -> Millis {
        self.at
    }

    pub fn records(&self) -> &[ProcRecord] {
        &self.records
    }

    /// The record for exactly this process. A pid that is present with a different start time
    /// is a different process and yields `None` (PS2).
    pub fn lookup(&self, process: ProcessRef) -> Option<&ProcRecord> {
        self.records
            .binary_search_by_key(&process, |r| r.process)
            .ok()
            .and_then(|i| self.records.get(i))
    }

    /// The sum of every process's usage; `None` on overflow.
    pub fn total(&self) -> Option<Usage> {
        self.records
            .iter()
            .try_fold(Usage::ZERO, |acc, r| acc.checked_add(&r.usage))
    }
}

/// One cgroup in a snapshot: what the kernel accounts to it, which includes memory no process
/// owns (page cache, kernel memory) and processes that exited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CgroupRecord {
    pub path: CgroupPath,
    pub usage: Usage,
    /// How many processes are in it and its descendants.
    pub processes: u32,
}

/// The cgroups of interest at one instant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CgroupSnapshot {
    pub at: Millis,
    pub cgroups: Vec<CgroupRecord>,
}

impl CgroupSnapshot {
    pub fn lookup(&self, path: &CgroupPath) -> Option<&CgroupRecord> {
        self.cgroups.iter().find(|c| &c.path == path)
    }
}
