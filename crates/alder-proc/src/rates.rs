//! Rates from two snapshots and an elapsed time passed in.

use std::collections::BTreeMap;

use crate::{
    BytesPerSec, CpuLoad, GroupKey, Groups, Millis, ProcError, ProcSnapshot, ProcessRef, Usage,
};

/// What a process or group did per second between two snapshots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rates {
    pub cpu: CpuLoad,
    pub read: BytesPerSec,
    pub written: BytesPerSec,
    pub net_rx: BytesPerSec,
    pub net_tx: BytesPerSec,
}

impl Rates {
    fn checked_add(&self, o: &Rates) -> Option<Rates> {
        Some(Rates {
            cpu: self.cpu.checked_add(o.cpu)?,
            read: self.read.checked_add(o.read)?,
            written: self.written.checked_add(o.written)?,
            net_rx: self.net_rx.checked_add(o.net_rx)?,
            net_tx: self.net_tx.checked_add(o.net_tx)?,
        })
    }
}

pub(crate) fn per_second(delta: u64, elapsed: Millis) -> Result<u64, ProcError> {
    let scaled = u128::from(delta)
        .checked_mul(1000)
        .ok_or(ProcError::Overflow)?;
    let value = scaled
        .checked_div(u128::from(elapsed.get()))
        .ok_or(ProcError::ZeroElapsed)?;
    u64::try_from(value).ok().ok_or(ProcError::Overflow)
}

/// The rates of one process (or one total) between two readings of its counters. A counter
/// that went down (the process was replaced, or the counter wrapped) counts as no progress.
/// [`ProcError::ZeroElapsed`] if `elapsed` is zero.
pub fn rates_between(prev: &Usage, next: &Usage, elapsed: Millis) -> Result<Rates, ProcError> {
    // CPU: microseconds per millisecond is tenths of a core; hundredths of a percent are 10x that.
    let cpu_delta = next.cpu.saturating_sub(prev.cpu).get();
    let cpu = u128::from(cpu_delta)
        .checked_mul(10)
        .ok_or(ProcError::Overflow)?
        .checked_div(u128::from(elapsed.get()))
        .ok_or(ProcError::ZeroElapsed)?;
    let cpu = u64::try_from(cpu).ok().ok_or(ProcError::Overflow)?;
    Ok(Rates {
        cpu: CpuLoad::new(cpu),
        read: BytesPerSec::new(per_second(
            next.read.saturating_sub(prev.read).get(),
            elapsed,
        )?),
        written: BytesPerSec::new(per_second(
            next.written.saturating_sub(prev.written).get(),
            elapsed,
        )?),
        net_rx: BytesPerSec::new(per_second(
            next.net_rx.saturating_sub(prev.net_rx).get(),
            elapsed,
        )?),
        net_tx: BytesPerSec::new(per_second(
            next.net_tx.saturating_sub(prev.net_tx).get(),
            elapsed,
        )?),
    })
}

/// The rate of every process present in both snapshots (the same [`ProcessRef`], so a reused
/// pid is not compared with its predecessor). The elapsed time is `next.at() - prev.at()`.
pub fn process_rates(
    prev: &ProcSnapshot,
    next: &ProcSnapshot,
) -> Result<BTreeMap<ProcessRef, Rates>, ProcError> {
    let elapsed = Millis::new(next.at().get().saturating_sub(prev.at().get()));
    let mut out = BTreeMap::new();
    for record in next.records() {
        if let Some(before) = prev.lookup(record.process) {
            out.insert(
                record.process,
                rates_between(&before.usage, &record.usage, elapsed)?,
            );
        }
    }
    Ok(out)
}

/// A group's rate: the sum of its members' rates, over the members that were also in `prev`.
/// A process that exited between the snapshots takes its counters with it and does not make the
/// group's rate go negative.
pub fn group_rates(
    prev: &ProcSnapshot,
    next: &ProcSnapshot,
    groups: &Groups,
) -> Result<BTreeMap<GroupKey, Rates>, ProcError> {
    let per_process = process_rates(prev, next)?;
    let mut out = BTreeMap::new();
    for group in &groups.groups {
        let mut sum = Rates::default();
        for member in &group.members {
            if let Some(r) = per_process.get(&member.process) {
                sum = sum.checked_add(r).ok_or(ProcError::Overflow)?;
            }
        }
        out.insert(group.key.clone(), sum);
    }
    Ok(out)
}
