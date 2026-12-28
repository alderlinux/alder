use std::collections::HashMap;
use std::fs;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::PathBuf;

use alder_admin::{AdminError, EndProcess, Granted, ProcInfo, Processes, SignalKind, parse_stat};
use rustix::process::{PidfdFlags, Signal};

/// Processes through a `pidfd`: the process is opened, its start time is read again, and the
/// signal goes through the handle, so a pid reused in between receives nothing (AD6).
#[derive(Debug)]
pub struct RealProcs {
    proc: PathBuf,
    handles: HashMap<u64, OwnedFd>,
    next: u64,
}

impl RealProcs {
    /// `proc` is `/proc`.
    pub fn new(proc: impl Into<PathBuf>) -> Self {
        Self {
            proc: proc.into(),
            handles: HashMap::new(),
            next: 0,
        }
    }

    fn stat(&self, pid: u32) -> Result<Option<ProcInfo>, AdminError> {
        match fs::read_to_string(self.proc.join(pid.to_string()).join("stat")) {
            Ok(text) => Ok(parse_stat(&text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound || e.raw_os_error() == Some(3) => {
                Ok(None)
            }
            Err(_) => Err(AdminError::Failed),
        }
    }
}

impl Processes for RealProcs {
    fn info(&mut self, pid: u32) -> Result<Option<ProcInfo>, AdminError> {
        self.stat(pid)
    }

    fn own_pid(&self) -> u32 {
        std::process::id()
    }

    fn open(
        &mut self,
        _g: &Granted<EndProcess>,
        pid: u32,
    ) -> Result<Option<(u64, u64)>, AdminError> {
        let Some(raw) = i32::try_from(pid)
            .ok()
            .and_then(rustix::process::Pid::from_raw)
        else {
            return Ok(None);
        };
        let fd = match rustix::process::pidfd_open(raw, PidfdFlags::empty()) {
            Ok(fd) => fd,
            Err(e) if e == rustix::io::Errno::SRCH => return Ok(None),
            Err(_) => return Err(AdminError::Failed),
        };
        // The start time, read now that the handle exists...
        let Some(info) = self.stat(pid)? else {
            return Ok(None);
        };
        // ...and proof the handle still names that pid: if the process had been reaped before the
        // read, the pid could belong to another process and the handle says -1.
        let fdinfo = fs::read_to_string(format!("/proc/self/fdinfo/{}", fd.as_raw_fd()))
            .map_err(|_e| AdminError::Failed)?;
        let still = fdinfo
            .lines()
            .find_map(|l| l.strip_prefix("Pid:"))
            .and_then(|v| v.trim().parse::<i64>().ok());
        if still != Some(i64::from(pid)) {
            return Ok(None);
        }
        self.next = self.next.saturating_add(1);
        self.handles.insert(self.next, fd);
        Ok(Some((self.next, info.start)))
    }

    fn send(
        &mut self,
        _g: &Granted<EndProcess>,
        handle: u64,
        signal: SignalKind,
    ) -> Result<bool, AdminError> {
        let Some(fd) = self.handles.remove(&handle) else {
            return Err(AdminError::Failed);
        };
        let sig = match signal {
            SignalKind::Terminate => Signal::TERM,
            SignalKind::Kill => Signal::KILL,
        };
        match rustix::process::pidfd_send_signal(&fd, sig) {
            Ok(()) => Ok(true),
            Err(e) if e == rustix::io::Errno::SRCH => Ok(false),
            Err(_) => Err(AdminError::Failed),
        }
    }
}
