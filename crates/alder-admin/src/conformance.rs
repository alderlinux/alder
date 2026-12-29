//! What every [`Admin`] does, whether it is the fake or the client of the real service over the
//! bus. The caller arranges a live process at `(live_pid, live_start)`.

use crate::{Admin, AdminError, Refusal, SignalKind};

/// Checks `SignalProcess` behaviour against any [`Admin`] implementation.
pub fn admin<A: Admin>(admin: &mut A, live_pid: u32, live_start: u64) -> Result<(), String> {
    if admin.signal(1, 1, SignalKind::Kill) != Err(AdminError::Refused(Refusal::ProtectedProcess)) {
        return Err("pid 1 was not refused".to_owned());
    }
    if admin.signal(live_pid, live_start.saturating_add(1), SignalKind::Kill) != Ok(false) {
        return Err("a reused pid was not reported absent".to_owned());
    }
    if admin.signal(live_pid, live_start, SignalKind::Terminate) != Ok(true) {
        return Err("the live process was not signalled".to_owned());
    }
    Ok(())
}
