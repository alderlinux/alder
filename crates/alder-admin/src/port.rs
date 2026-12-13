//! The client's port and its fake.

use crate::authority::{FakeAuthority, Verdict};
use crate::process::{ProcInfo, Processes};
use crate::service::{Backend, MemJournal, Service};
use crate::tree::MemTree;
use crate::{AdminError, Caller, SignalKind};

/// What Editor and Monitor call. The real one is a client of `dev.alderlinux.Admin1`.
pub trait Admin {
    /// Replaces or creates one regular file strictly below `/etc` with `content` if its SHA-256
    /// is `expected` (`""`: it must not exist). Returns the SHA-256 now on disk. Asks the person.
    fn write_file(
        &mut self,
        path: &str,
        expected: &str,
        content: &[u8],
    ) -> Result<String, AdminError>;
    /// Sends `signal` to the process with this pid and start time. `false`: there is no such
    /// process, and nothing was sent. Asks the person.
    fn signal(&mut self, pid: u32, start_time: u64, signal: SignalKind)
    -> Result<bool, AdminError>;
}

/// A process table in memory.
#[derive(Clone, Debug, Default)]
pub struct MemProcesses {
    own: u32,
    procs: std::collections::BTreeMap<u32, ProcInfo>,
    infos: Vec<u32>,
    opened: Vec<u32>,
    sent: Vec<(u32, SignalKind)>,
    /// After `info(pid)` is asked, the pid becomes this process: it was reused in between.
    reuse: Option<(u32, ProcInfo)>,
}

impl MemProcesses {
    pub fn new(own_pid: u32) -> Self {
        Self {
            own: own_pid,
            ..Self::default()
        }
    }

    pub fn add(&mut self, pid: u32, start: u64, name: &str, kernel_thread: bool) {
        self.procs.insert(
            pid,
            ProcInfo {
                start,
                name: name.to_owned(),
                kernel_thread,
            },
        );
    }

    pub fn reuse_after_info(&mut self, pid: u32, start: u64) {
        self.reuse = Some((
            pid,
            ProcInfo {
                start,
                name: "other".to_owned(),
                kernel_thread: false,
            },
        ));
    }

    /// Pids looked at, opened and signalled, in order.
    pub fn infos(&self) -> &[u32] {
        &self.infos
    }
    pub fn opened(&self) -> &[u32] {
        &self.opened
    }
    pub fn sent(&self) -> &[(u32, SignalKind)] {
        &self.sent
    }
}

impl Processes for MemProcesses {
    fn info(&mut self, pid: u32) -> Result<Option<ProcInfo>, AdminError> {
        self.infos.push(pid);
        let found = self.procs.get(&pid).cloned();
        if let Some((p, new)) = self.reuse.take_if(|(p, _)| *p == pid) {
            self.procs.insert(p, new);
        }
        Ok(found)
    }

    fn own_pid(&self) -> u32 {
        self.own
    }

    fn open(
        &mut self,
        _g: &crate::Granted<crate::EndProcess>,
        pid: u32,
    ) -> Result<Option<(u64, u64)>, AdminError> {
        self.opened.push(pid);
        Ok(self.procs.get(&pid).map(|i| (u64::from(pid), i.start)))
    }

    fn send(
        &mut self,
        _g: &crate::Granted<crate::EndProcess>,
        handle: u64,
        signal: SignalKind,
    ) -> Result<bool, AdminError> {
        let pid = u32::try_from(handle).map_err(|_e| AdminError::Failed)?;
        if self.procs.contains_key(&pid) {
            self.sent.push((pid, signal));
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

/// The fake [`Admin`]: the real logic over an in-memory tree and process table, with an authority
/// that says yes or no. Tests arrange and inspect `service`.
pub struct FakeAdmin {
    pub service: Service<MemTree, MemProcesses, FakeAuthority, MemJournal>,
    pub caller: Caller,
}

impl FakeAdmin {
    pub fn new(tree: MemTree, procs: MemProcesses, authority: FakeAuthority) -> Self {
        Self {
            service: Service::new(tree, procs, authority, MemJournal::default()),
            caller: Caller {
                bus_name: ":1.1".to_owned(),
                uid: Some(1000),
                pid: Some(4242),
            },
        }
    }

    /// An administrator who always says yes, an empty `/etc` and no processes.
    pub fn allowing() -> Self {
        Self::new(
            MemTree::new(),
            MemProcesses::new(999),
            FakeAuthority::saying(Verdict::Yes),
        )
    }
}

impl Admin for FakeAdmin {
    fn write_file(
        &mut self,
        path: &str,
        expected: &str,
        content: &[u8],
    ) -> Result<String, AdminError> {
        let caller = self.caller.clone();
        self.service.write_file(&caller, path, expected, content)
    }

    fn signal(
        &mut self,
        pid: u32,
        start_time: u64,
        signal: SignalKind,
    ) -> Result<bool, AdminError> {
        let caller = self.caller.clone();
        self.service
            .signal_process(&caller, pid, start_time, signal.word())
    }
}
