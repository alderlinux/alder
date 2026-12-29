//! `14j`: the Power page fixture (`power-battery`) — laptop on battery drawing
//! 31 W during a build, with battery level, time left, health, charge limit
//! (no schedule), Balanced power mode with offered alternatives, and attributed
//! power estimates strictly bounded by measured draw (MN10).
use super::*;
use crate::power::{PowerMode, PowerProfileSnapshot};

/// `14j-monitor-power-dark`: 82% on battery, 1 h 50 min left, 91% health, 80%
/// charge limit (no schedule), Balanced power mode, drawing 31 W with a
/// 61-point minute trace and MN10-bounded estimates.
pub fn power_battery() -> Option<Readings> {
    let mut r = graphics::graphics_shared()?;
    r.battery = Some(Battery {
        level: Permille::new(820).ok()?,
        state: BatteryState::OnBattery,
        left: Some(Millis(6_600_000)),
        health: Permille::new(910).ok(),
        charge_limit: Permille::new(800).ok(),
    });
    r.draw = Some(Draw {
        power: Milliwatts::new(31_000),
    });
    let swell = |i: u64, period: u64, step: u64| {
        let at = i.checked_rem(period).unwrap_or_default();
        at.min(period.saturating_sub(at)).saturating_mul(step)
    };
    r.draw_history = (0..59u64)
        .map(|i| {
            let base: u64 = if i < 12 { 22_000 } else { 29_000 };
            let mw = base
                .saturating_add(swell(i, 19, 1_900))
                .saturating_add(swell(i, 7, 1_600))
                .saturating_add(swell(i, 5, 900));
            Milliwatts::new(mw.min(54_000))
        })
        .chain([Milliwatts::new(31_000)])
        .collect();
    r.power_profile = Some(PowerProfileSnapshot {
        active: Some(PowerMode::Balanced),
        offered: vec![
            PowerMode::PowerSaver,
            PowerMode::Balanced,
            PowerMode::Performance,
        ],
    });
    Some(r)
}
