//! Signalling one process (AD6): look, ask, open, read the start time again through the handle,
//! signal through it.

use crate::authority::{EndProcess, Granted};
use crate::{AdminError, Refusal, SignalKind};

/// What is known about a pid without privilege.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcInfo {
    /// Field 22 of `/proc/<pid>/stat`.
    pub start: u64,
    pub name: String,
    pub kernel_thread: bool,
}

/// The process effects. `open` and `send` take the token only a polkit yes makes (AD3).
pub trait Processes {
    /// What the process is now, `None` if there is none. No effect; may be called before asking.
    fn info(&mut self, pid: u32) -> Result<Option<ProcInfo>, AdminError>;
    /// The helper's own pid.
    fn own_pid(&self) -> u32;
    /// A handle on the process now at `pid`, with its start time read again through that handle.
    /// `None` if there is none.
    fn open(
        &mut self,
        grant: &Granted<EndProcess>,
        pid: u32,
    ) -> Result<Option<(u64, u64)>, AdminError>;
    /// Signals through the handle; `false` if the process has gone meanwhile.
    fn send(
        &mut self,
        grant: &Granted<EndProcess>,
        handle: u64,
        signal: SignalKind,
    ) -> Result<bool, AdminError>;
}

/// The checks that need no authority, in the order they are made. `Ok(Some(info))` if the request
/// may go on to polkit; `Ok(None)` if there is nothing to signal (no such process, or the pid is
/// another process now), which is `sent = false` and asks nobody.
pub fn precheck<P: Processes>(
    procs: &mut P,
    pid: u32,
    start: u64,
) -> Result<Option<ProcInfo>, AdminError> {
    // pid 0 would be a group, 1 is init, and the helper does not end itself.
    if pid == 0 || pid == 1 || pid == procs.own_pid() {
        return Err(AdminError::Refused(Refusal::ProtectedProcess));
    }
    let Some(info) = procs.info(pid)? else {
        return Ok(None);
    };
    if info.kernel_thread {
        return Err(AdminError::Refused(Refusal::ProtectedProcess));
    }
    if info.start != start {
        return Ok(None);
    }
    Ok(Some(info))
}

/// After the yes: opens the process, checks through the handle that it is still the one named, and
/// signals through the handle. `false` if it is not.
pub fn deliver<P: Processes>(
    procs: &mut P,
    grant: &Granted<EndProcess>,
    pid: u32,
    start: u64,
    signal: SignalKind,
) -> Result<bool, AdminError> {
    let Some((handle, start_now)) = procs.open(grant, pid)? else {
        return Ok(false);
    };
    if start_now != start {
        return Ok(false);
    }
    procs.send(grant, handle, signal)
}

/// The kernel's flag for a kernel thread, in field 9 of `/proc/<pid>/stat`.
const PF_KTHREAD: u64 = 0x0020_0000;

/// Reads `/proc/<pid>/stat`: the name between the first `(` and the last `)`, the flags (field 9)
/// and the start time (field 22). Total: any text gives `Some` or `None`.
pub fn parse_stat(text: &str) -> Option<ProcInfo> {
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    if close <= open {
        return None;
    }
    let name = text.get(open.checked_add(1)?..close)?;
    let rest = text.get(close.checked_add(1)?..)?;
    // After the name: state is field 3, so field N is at index N - 3.
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let flags = fields.get(6)?.parse::<u64>().ok()?;
    let start = fields.get(19)?.parse::<u64>().ok()?;
    Some(ProcInfo {
        start,
        name: name.to_owned(),
        kernel_thread: flags & PF_KTHREAD != 0,
    })
}
