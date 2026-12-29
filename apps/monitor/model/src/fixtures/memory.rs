//! `14f`: the Memory page fixture (`memory-building`) with a 61-point minute
//! stacked history that reconciles strictly with `total - available`, plus
//! zram compressed swap and measured `Pressure::None`.
use super::*;
use alder_proc::machine::{Pressure, Swap, Zram};

/// `14f-monitor-memory`: 32 GB laptop, rust building, 14.4 GB in use
/// (7.1 GB Apps, 5.9 GB Groves, 1.4 GB System), 17.6 GB available, 9.6 GB cache,
/// 300 MB compressed swap of 16 GB, pressure None.
pub fn memory_building() -> Option<Readings> {
    let mut r = overview_building()?;
    r.memory.zram = Some(Zram {
        stored: Bytes::new(900_000_000),
        compressed: Bytes::new(300_000_000),
    });
    r.memory.swap = Some(Swap {
        total: Bytes::new(16_000_000_000),
        free: Bytes::new(15_100_000_000),
    });
    r.memory.pressure = Some(Pressure::None);
    // Match 14f's 8 GB limit on rust and 5.1 GB charged in rust + 0.8 GB in work = 5.9 GB Groves.
    if let Some(rust) = r.groves.running.get_mut(&GroveKey::new("rust")) {
        rust.memory_limit = Some(Bytes::new(8_000_000_000));
    }
    let total = r.memory.total;
    let mut minute = crate::memory::MemoryMinute::default();
    // 60 prior points building up gently from 08:10 (index 14), ending on the live tick.
    for i in 0..60u64 {
        let wave = |period: u64, amp: u64| {
            let phase = i.checked_rem(period).unwrap_or(0);
            phase.min(period.saturating_sub(phase)).saturating_mul(amp)
        };
        let apps = 6_700_000_000u64.saturating_add(wave(19, 60_000_000));
        let groves = if i < 14 {
            3_900_000_000u64.saturating_add(wave(11, 30_000_000))
        } else {
            let ramp = i.saturating_sub(14).min(45).saturating_mul(42_000_000);
            4_000_000_000u64
                .saturating_add(ramp)
                .saturating_add(wave(13, 25_000_000))
        };
        let system = 1_340_000_000u64.saturating_add(wave(17, 15_000_000));
        minute.push_reconciled(
            total,
            Bytes::new(apps),
            Bytes::new(groves),
            Bytes::new(system),
        )?;
    }
    // Final tick goes through the exact same reconciliation as a live poll.
    let accounts = r.accounts();
    minute.record(&r, &accounts);
    minute.annotation = Some(Text::new("08:10 · cargo build started"));
    r.memory_minute = minute;
    Some(r)
}
