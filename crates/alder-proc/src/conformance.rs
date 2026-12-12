//! The conformance suite for [`Procs`], [`Cgroups`] and [`Signals`]. [`MemProcs`](crate::MemProcs)
//! and the `/proc` adapter (`alder-procfs`) both run it, so the fake and the real thing agree on
//! what the contract says.
//!
//! Each function takes an implementation already holding the fixture's world and panics-free
//! returns `Err(reason)` on the first disagreement, so a test asserts `Ok(())`.

use crate::{
    CgroupSnapshot, Cgroups, Delivery, Pid, ProcRecord, ProcSnapshot, ProcessRef, Procs, Signal,
    Signals, StartTime,
};

/// The processes the implementation was built over.
pub fn procs<P: Procs>(procs: &mut P, world: &[ProcRecord]) -> Result<(), String> {
    let snapshot = procs.snapshot().map_err(|e| format!("snapshot: {e}"))?;
    for expected in world {
        let got = snapshot
            .lookup(expected.process)
            .ok_or_else(|| format!("{} missing from the snapshot", expected.process.pid.get()))?;
        if got != expected {
            return Err(format!("record differs: {got:?} != {expected:?}"));
        }
    }
    // A snapshot lists processes in order of ProcessRef, each once.
    for pair in snapshot.records().windows(2) {
        if let [a, b] = pair
            && a.process >= b.process
        {
            return Err("snapshot is not strictly ordered".to_owned());
        }
    }
    // find: present, same pid with another start time (PS2), absent.
    for expected in world {
        let found = procs
            .find(expected.process)
            .map_err(|e| format!("find: {e}"))?;
        if found.as_ref() != Some(expected) {
            return Err("find did not return the record".to_owned());
        }
        let reused = ProcessRef::new(
            expected.process.pid,
            StartTime::new(expected.process.start.get().wrapping_add(1)),
        );
        if procs
            .find(reused)
            .map_err(|e| format!("find: {e}"))?
            .is_some()
        {
            return Err("a reused pid was found (PS2)".to_owned());
        }
    }
    let absent = ProcessRef::new(Pid::new(u32::MAX), StartTime::new(1));
    if procs
        .find(absent)
        .map_err(|e| format!("find: {e}"))?
        .is_some()
    {
        return Err("an absent process was found".to_owned());
    }
    Ok(())
}

/// The cgroups the implementation was built over: each expected record is in a snapshot.
pub fn cgroups<C: Cgroups>(cgroups: &mut C, world: &CgroupSnapshot) -> Result<(), String> {
    let snapshot = cgroups.snapshot().map_err(|e| format!("snapshot: {e}"))?;
    for expected in &world.cgroups {
        let got = snapshot
            .lookup(&expected.path)
            .ok_or_else(|| format!("{} missing", expected.path))?;
        if got != expected {
            return Err(format!("record differs: {got:?} != {expected:?}"));
        }
    }
    Ok(())
}

/// `live` is a process the implementation can signal; `reused` names the same pid with a start
/// time that is not the live one. The caller checks afterwards what was really sent.
pub fn signals<S: Signals>(
    signals: &mut S,
    live: ProcessRef,
    reused: ProcessRef,
) -> Result<(), String> {
    if signals
        .send(reused, Signal::Terminate)
        .map_err(|e| format!("send: {e}"))?
        != Delivery::Gone
    {
        return Err("a reused pid was signalled (PS2)".to_owned());
    }
    if signals
        .send(live, Signal::Terminate)
        .map_err(|e| format!("send: {e}"))?
        != Delivery::Sent
    {
        return Err("a live process was not signalled".to_owned());
    }
    Ok(())
}

/// A snapshot is a valid argument to the suite's expectations (convenience for fixtures).
pub fn world_of(snapshot: &ProcSnapshot) -> Vec<ProcRecord> {
    snapshot.records().to_vec()
}
