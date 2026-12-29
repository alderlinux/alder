use alder_domain::Millis as DomainMillis;
use alder_proc::machine::{
    CoreTime, MachineReading, MemoryReading, Milliwatts, ProcessorReading, Ticks,
};
use alder_proc::{AppKey, Bytes, GroveKey, Millis, ProcSnapshot};
use alder_view::{Permille, Text, Trailing};
use proptest::prelude::*;

use crate::power::{
    PowerCommand, PowerEvent, PowerMode, PowerProfileSnapshot, PowerProfileState, attribute_power,
    suggest_mode,
};
use crate::{Battery, BatteryState, Draw, ProcessGroup, Sample, Sampler, fixtures, overview};

fn power_sidebar_row(view: &crate::OverviewView) -> Option<alder_view::Row> {
    view.sidebar
        .as_ref()
        .unwrap()
        .sections()
        .iter()
        .flat_map(|s| &s.rows)
        .find(|r| r.id.as_str() == "power")
        .cloned()
}

#[test]
fn power_battery_fixture_matches_design_and_has_no_schedule() {
    let readings = fixtures::power_battery().unwrap();
    let view = overview(&readings);
    let row = power_sidebar_row(&view).unwrap();
    assert!(matches!(&row.trailing, Trailing::Text(t) if t.as_str() == "31 W"));

    let page = view.power_page.as_ref().unwrap().as_ref().unwrap();
    let chart = page.chart.as_ref().unwrap();
    assert_eq!(chart.drawing.to_string(), "31 W");
    assert_eq!(chart.top.to_string(), "60 W");
    assert_eq!(chart.middle.to_string(), "30 W");
    assert_eq!(chart.chart.lines.len(), 1);
    assert_eq!(chart.chart.lines[0].series.points.len(), 60);

    // Figures: Battery, Time left, Health, Charge limit (no schedule), Power mode.
    let bat = page.figures.battery.unwrap();
    assert_eq!(bat.level.to_string(), "82%");
    assert_eq!(bat.state_label(), Some("on battery"));
    let left = page.figures.time_left.as_ref().unwrap();
    assert_eq!(left.duration.to_string(), "1 h 50 min");
    assert_eq!(page.figures.health.unwrap().to_string(), "91%");
    assert_eq!(page.figures.charge_limit.unwrap().to_string(), "80%");
    assert_eq!(page.figures.power_mode, Some(PowerMode::Balanced));
    assert!(!page.headline.as_str().contains("Tuesday"));

    // Attributed estimates are labelled as estimates and bounded by 31 W (MN10).
    assert!(
        page.estimates_caption
            .as_ref()
            .unwrap()
            .as_str()
            .contains("Estimated")
    );
    assert!(!page.estimates.is_empty());
    let total_est: u64 = page.estimates.iter().map(|e| e.power.get()).sum();
    assert!(
        total_est <= 31_000,
        "estimates {total_est} mW exceeded measured 31000 mW"
    );
    for est in &page.estimates {
        assert!(est.row.label.as_str().contains("estimated"));
    }

    // Suggestion offers Power saver with trade-off explanation; does not auto-switch.
    let suggestion = page.suggestion.as_ref().unwrap();
    assert_eq!(suggestion.target, PowerMode::PowerSaver);
    assert_eq!(suggestion.button_label.as_str(), "Power saver");
    assert!(!suggestion.explanation.as_str().is_empty());
}

#[test]
fn all_four_hardware_shapes_behave_honestly() {
    // Shape 1: Battery + power meter.
    let shape1 = fixtures::power_battery().unwrap();
    let v1 = overview(&shape1);
    assert!(power_sidebar_row(&v1).is_some());
    let p1 = v1.power_page.unwrap().unwrap();
    assert!(p1.chart.is_some());
    assert!(p1.figures.battery.is_some());
    assert!(!p1.estimates.is_empty());

    // Shape 2: Battery, plugged in with NO meter -> Power in sidebar with no draw,
    // no chart, NO estimates (MN10), battery figures kept.
    let mut shape2 = fixtures::power_battery().unwrap();
    shape2.battery = Some(Battery {
        level: Permille::new(800).unwrap(),
        state: BatteryState::PluggedIn,
        left: None,
        health: Permille::new(910).ok(),
        charge_limit: Permille::new(800).ok(),
    });
    shape2.draw = None;
    shape2.draw_history.clear();
    let v2 = overview(&shape2);
    let row2 = power_sidebar_row(&v2).unwrap();
    assert_eq!(row2.trailing, Trailing::None);
    let p2 = v2.power_page.unwrap().unwrap();
    assert!(p2.chart.is_none());
    assert!(p2.estimates.is_empty());
    assert!(p2.estimates_caption.is_none());
    assert_eq!(p2.figures.battery.unwrap().state, BatteryState::PluggedIn);
    assert!(p2.figures.time_left.is_none());

    // Shape 3: Meter-only desktop (no battery, has power meter) -> Power in sidebar with watts,
    // chart + estimates shown, ALL battery figures omitted (MN2).
    let mut shape3 = fixtures::power_battery().unwrap();
    shape3.battery = None;
    shape3.draw = Some(Draw {
        power: Milliwatts::new(45_000),
    });
    shape3.draw_history = vec![Milliwatts::new(42_000), Milliwatts::new(45_000)];
    let v3 = overview(&shape3);
    let row3 = power_sidebar_row(&v3).unwrap();
    assert!(matches!(&row3.trailing, Trailing::Text(t) if t.as_str() == "45 W"));
    let p3 = v3.power_page.unwrap().unwrap();
    assert!(p3.chart.is_some());
    assert_eq!(p3.chart.as_ref().unwrap().drawing.to_string(), "45 W");
    assert!(p3.figures.battery.is_none());
    assert!(p3.figures.time_left.is_none());
    assert!(p3.figures.health.is_none());
    assert!(p3.figures.charge_limit.is_none());
    assert!(!p3.estimates.is_empty());
    assert!(p3.estimates.iter().map(|e| e.power.get()).sum::<u64>() <= 45_000);

    // Shape 4: Neither battery nor meter -> Power OMITTED from sidebar (RFC Q5 / MN2).
    let mut shape4 = fixtures::power_battery().unwrap();
    shape4.battery = None;
    shape4.draw = None;
    shape4.draw_history.clear();
    let v4 = overview(&shape4);
    assert!(power_sidebar_row(&v4).is_none());
    assert!(v4.power_page.unwrap().is_none());
}

#[test]
fn power_profile_refusal_and_unoffered_mode_are_handled_cleanly() {
    let mut state = PowerProfileState::default();
    assert_eq!(
        state.step(PowerEvent::Observed {
            active: Some(PowerMode::Balanced),
            offered: vec![PowerMode::PowerSaver, PowerMode::Balanced],
        }),
        PowerCommand::None
    );

    // Unoffered mode emits NO command and surfaces a clean message.
    assert_eq!(
        state.step(PowerEvent::UserSelectedMode(PowerMode::Performance)),
        PowerCommand::None
    );
    assert_eq!(state.active, Some(PowerMode::Balanced));
    assert!(state.pending.is_none());
    assert!(state.error.is_some());

    // Offered mode emits SetPowerProfile.
    assert_eq!(
        state.step(PowerEvent::UserSelectedMode(PowerMode::PowerSaver)),
        PowerCommand::SetPowerProfile(PowerMode::PowerSaver)
    );
    assert_eq!(state.pending, Some(PowerMode::PowerSaver));

    // Refusal clears pending, preserves confirmed Balanced mode, and reports reason.
    assert_eq!(
        state.step(PowerEvent::ProfileRefused {
            mode: PowerMode::PowerSaver,
            reason: Text::new("Not authorised"),
        }),
        PowerCommand::None
    );
    assert_eq!(state.active, Some(PowerMode::Balanced));
    assert!(state.pending.is_none());
    assert!(
        state
            .error
            .as_ref()
            .unwrap()
            .as_str()
            .contains("Not authorised")
    );
}

#[test]
fn sampler_wires_measured_power_draw_and_resets_on_gap() {
    let sample = |at_ms: u64, power: Option<u64>, battery: Option<Battery>| {
        let at = Millis::new(at_ms);
        let mut machine = MachineReading::new(
            at,
            ProcessorReading {
                total: CoreTime {
                    busy: Ticks::new(at_ms),
                    total: Ticks::new(at_ms.saturating_mul(2)),
                },
                cores: vec![CoreTime {
                    busy: Ticks::new(at_ms),
                    total: Ticks::new(at_ms.saturating_mul(2)),
                }],
                ..Default::default()
            },
            MemoryReading {
                total: Bytes::new(16_000_000_000),
                available: Bytes::new(8_000_000_000),
                cache: Bytes::new(2_000_000_000),
                swap: None,
                zram: None,
                pressure: None,
            },
        );
        machine.power = power.map(Milliwatts::new);
        Sample {
            machine,
            processes: ProcSnapshot::new(at, Vec::new()).unwrap(),
            details: Default::default(),
            folders: Default::default(),
            cpusets: Default::default(),
            scopes: None,
            groves: Default::default(),
            battery,
            power_profile: Some(PowerProfileSnapshot {
                active: Some(PowerMode::Balanced),
                offered: vec![PowerMode::PowerSaver, PowerMode::Balanced],
            }),
            wifi: None,
            drives: Vec::new(),
            capacity: None,
            viewer: None,
            owner_names: Default::default(),
            now: alder_domain::Timestamp::from_millis(at_ms),
        }
    };

    let mut sampler = Sampler::default();
    let v1 = sampler.step(Some(sample(1_000, None, None))).unwrap();
    assert!(power_sidebar_row(&v1).is_none());
    assert!(v1.power_page.unwrap().is_none());

    let v2 = sampler
        .step(Some(sample(2_000, Some(22_000), None)))
        .unwrap();
    let p2 = v2.power_page.unwrap().unwrap();
    assert_eq!(p2.chart.as_ref().unwrap().drawing.to_string(), "22 W");
    assert_eq!(
        p2.chart.as_ref().unwrap().chart.lines[0]
            .series
            .points
            .len(),
        1
    );

    let v3 = sampler
        .step(Some(sample(3_000, Some(25_000), None)))
        .unwrap();
    let p3 = v3.power_page.unwrap().unwrap();
    assert_eq!(
        p3.chart.as_ref().unwrap().chart.lines[0]
            .series
            .points
            .len(),
        2
    );

    // Missed tick (gap > 2s) resets the trace without bridging.
    let v4 = sampler
        .step(Some(sample(9_000, Some(18_000), None)))
        .unwrap();
    let p4 = v4.power_page.unwrap().unwrap();
    assert_eq!(
        p4.chart.as_ref().unwrap().chart.lines[0]
            .series
            .points
            .len(),
        1
    );
}

fn arb_mode() -> impl Strategy<Value = PowerMode> {
    prop_oneof![
        Just(PowerMode::PowerSaver),
        Just(PowerMode::Balanced),
        Just(PowerMode::Performance),
    ]
}

fn arb_event() -> impl Strategy<Value = PowerEvent> {
    prop_oneof![
        (
            prop::option::of(arb_mode()),
            prop::collection::vec(arb_mode(), 0..=4)
        )
            .prop_map(|(active, offered)| PowerEvent::Observed { active, offered }),
        arb_mode().prop_map(PowerEvent::UserSelectedMode),
        arb_mode().prop_map(PowerEvent::ProfileApplied),
        arb_mode().prop_map(|mode| PowerEvent::ProfileRefused {
            mode,
            reason: Text::new("refused"),
        }),
        Just(PowerEvent::DismissError),
        (
            any::<bool>(),
            prop::option::of(0u64..200_000u64),
            any::<bool>()
        )
            .prop_map(|(on_battery, draw, heavy_load)| PowerEvent::SampleUpdated {
                on_battery,
                draw: draw.map(Milliwatts::new),
                heavy_load,
            }),
    ]
}

proptest! {
    /// MN6: over arbitrary event sequences, ONLY an explicit `UserSelectedMode`
    /// for an offered mode that differs from `active` can emit `SetPowerProfile`.
    #[test]
    fn mn6_mode_needs_a_click(events in prop::collection::vec(arb_event(), 1..60)) {
        let mut state = PowerProfileState::default();
        for event in events {
            let offered_before = state.offered.clone();
            let active_before = state.active;
            let cmd = state.step(event.clone());
            match (&event, cmd) {
                (PowerEvent::UserSelectedMode(mode), PowerCommand::SetPowerProfile(target)) => {
                    prop_assert_eq!(*mode, target);
                    prop_assert!(offered_before.contains(&target));
                    prop_assert_ne!(active_before, Some(target));
                }
                (PowerEvent::UserSelectedMode(mode), PowerCommand::None) => {
                    prop_assert!(!offered_before.contains(mode) || active_before == Some(*mode));
                }
                (_, PowerCommand::SetPowerProfile(_)) => {
                    prop_assert!(false, "non-click event {:?} emitted SetPowerProfile", event);
                }
                (_, PowerCommand::None) => {}
            }
            // Suggestions never suggest an unoffered mode or the currently active mode.
            for on_battery in [false, true] {
                for building in [false, true] {
                    if let Some(s) = suggest_mode(state.active, &state.offered, on_battery, building) {
                        prop_assert!(state.offered.contains(&s.target));
                        prop_assert_ne!(Some(s.target), state.active);
                        prop_assert!(!s.explanation.as_str().is_empty());
                    }
                }
            }
        }
    }

    /// MN10: attributed power estimates NEVER exceed measured draw, and
    /// absent measurement produces NO estimates.
    #[test]
    fn mn10_estimates_never_exceed(
        measured in prop::option::of(0u64..10_000_000u64),
        weights in prop::collection::vec(0u64..10_000u64, 0..20),
        capacity in 0u64..10_000u64,
    ) {
        let groups: Vec<(ProcessGroup, u64)> = weights
            .into_iter()
            .enumerate()
            .map(|(i, w)| {
                let g = if i % 2 == 0 {
                    ProcessGroup::App(AppKey::new(&format!("app-{i}")))
                } else {
                    ProcessGroup::Grove(GroveKey::new(&format!("grove-{i}")))
                };
                (g, w)
            })
            .collect();
        let estimates = attribute_power(measured.map(Milliwatts::new), &groups, capacity);
        match measured {
            None => prop_assert!(estimates.is_empty()),
            Some(mw) => {
                let sum: u128 = estimates.iter().map(|(_, p)| u128::from(p.get())).sum();
                prop_assert!(sum <= u128::from(mw));
                for (_, p) in &estimates {
                    prop_assert!(p.get() > 0);
                }
            }
        }
    }

    /// MN2 across all Power hardware shapes and optional sub-sources.
    #[test]
    fn mn2_power_shapes_omit_absent_sources_and_page(
        has_battery in any::<bool>(),
        has_draw in any::<bool>(),
        draw_mw in 1u64..200_000u64,
        has_health in any::<bool>(),
        has_charge_limit in any::<bool>(),
        has_time_left in any::<bool>(),
        has_profile in any::<bool>(),
    ) {
        let mut r = fixtures::power_battery().unwrap();
        r.battery = has_battery.then(|| Battery {
            level: Permille::new(750).unwrap(),
            state: BatteryState::OnBattery,
            left: has_time_left.then_some(DomainMillis(3_600_000)),
            health: has_health.then(|| Permille::new(920).unwrap()),
            charge_limit: has_charge_limit.then(|| Permille::new(800).unwrap()),
        });
        r.draw = has_draw.then_some(Draw {
            power: Milliwatts::new(draw_mw),
        });
        r.draw_history = if has_draw {
            vec![Milliwatts::new(draw_mw)]
        } else {
            Vec::new()
        };
        r.power_profile = has_profile.then(|| PowerProfileSnapshot {
            active: Some(PowerMode::Balanced),
            offered: vec![PowerMode::PowerSaver, PowerMode::Balanced],
        });

        let view = overview(&r);
        let expect_page = has_battery || has_draw;
        prop_assert_eq!(power_sidebar_row(&view).is_some(), expect_page);
        let page = view.power_page.unwrap();
        prop_assert_eq!(page.is_some(), expect_page);
        if let Some(page) = page {
            prop_assert_eq!(page.chart.is_some(), has_draw);
            prop_assert_eq!(page.figures.battery.is_some(), has_battery);
            prop_assert_eq!(page.figures.time_left.is_some(), has_battery && has_time_left);
            prop_assert_eq!(page.figures.health.is_some(), has_battery && has_health);
            prop_assert_eq!(page.figures.charge_limit.is_some(), has_battery && has_charge_limit);
            prop_assert_eq!(page.figures.power_mode.is_some(), has_profile);
            if !has_draw {
                prop_assert!(page.estimates.is_empty());
            } else {
                let sum: u128 = page.estimates.iter().map(|e| u128::from(e.power.get())).sum();
                prop_assert!(sum <= u128::from(draw_mw));
            }
        }
    }
}
