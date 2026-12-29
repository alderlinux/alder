use super::*;
use crate::{Directory, fixtures, overview};
use alder_proc::{
    Bytes, CgroupPath, CpuLoad, GroveKey,
    machine::{Pressure, Swap, Zram},
};
use alder_view::Permille;
use groves_core::fake::FakeGroves;

#[test]
fn memory_building_reconciles_stack_figures_ranking_and_limits() {
    let r = fixtures::memory_building().unwrap();
    let view = overview(&r);
    let page = view.memory_page.unwrap();

    // Headline & figures match the 14f mockup story.
    assert_eq!(page.headline.in_use.unwrap().to_string(), "14.4 of 32 GB");
    assert_eq!(page.headline.available.to_string(), "17.6 GB");
    let (grove, held) = page.headline.building_grove.unwrap();
    assert_eq!(grove.as_str(), "rust");
    assert_eq!(held.to_string(), "5.1 GB");

    assert_eq!(page.figures.in_use.unwrap().to_string(), "14.4 GB");
    assert_eq!(page.figures.total.to_string(), "32 GB");
    assert_eq!(page.figures.available.to_string(), "17.6 GB");
    assert_eq!(page.figures.cache.to_string(), "9.6 GB");
    let zram = page.figures.compressed_swap.unwrap();
    assert_eq!(zram.compressed.to_string(), "300 MB");
    assert_eq!(zram.swap_total.unwrap().to_string(), "16 GB");
    assert_eq!(page.figures.pressure, Some(MemoryPressure::None));

    // Chart capacity and halfway labels come from actual total.
    let chart = page.chart.unwrap();
    assert_eq!(chart.top.to_string(), "32 GB");
    assert_eq!(chart.middle.to_string(), "16 GB");
    assert_eq!(chart.since.as_str(), "60 s ago");
    assert_eq!(
        chart.annotation.as_ref().map(|t| t.as_str()),
        Some("08:10 · cargo build started")
    );
    let split = chart.split.unwrap();
    assert_eq!(split.apps.current.to_string(), "7.1 GB");
    assert_eq!(split.groves.current.to_string(), "5.9 GB");
    assert_eq!(split.system.current.to_string(), "1.4 GB");
    assert_eq!(split.apps.series.points.len(), 60);

    // At every complete sample, stack height equals total minus available.
    for i in 0..split.apps.series.points.len() {
        let stack_sum = split.apps.series.points[i].get()
            + split.groves.series.points[i].get()
            + split.system.series.points[i].get();
        let total_point = chart.total.lines[0].series.points[i].get();
        assert_eq!(stack_sum, total_point, "mismatch at sample {i}");
    }
    let last_total = chart.total.lines[0].series.points.last().unwrap().get();
    let expected_last = Permille::of(
        r.memory.total.get() - r.memory.available.get(),
        r.memory.total.get(),
    )
    .unwrap()
    .get();
    assert_eq!(last_total, expected_last);

    // Users ranked strictly by charged bytes (rust 5.1 GB > Chrome 4.2 GB > VS Code 1.6 GB > work 800 MB).
    let names: Vec<_> = page
        .users
        .iter()
        .map(|u| (u.row.title.as_str(), u.charged.get()))
        .collect();
    assert_eq!(names[0], ("rust", 5_100_000_000));
    assert_eq!(names[1], ("Chrome", 4_200_000_000));
    assert_eq!(names[2], ("VS Code", 1_600_000_000));
    assert_eq!(names[3], ("work", 800_000_000));
    assert!(page.users.windows(2).all(|w| w[0].charged >= w[1].charged));

    // Groves against their limits: rust limited (8 GB), work unlimited ("no limit").
    assert!(page.groves_empty.is_none());
    assert_eq!(page.groves.len(), 2);
    let rust = page
        .groves
        .iter()
        .find(|g| g.key.as_str() == "rust")
        .unwrap();
    match rust.usage.as_ref().unwrap() {
        GroveMemoryUse::Limited {
            used,
            limit,
            figure,
            explanation,
            ..
        } => {
            assert_eq!(used.to_string(), "5.1 GB");
            assert_eq!(limit.to_string(), "8 GB");
            assert_eq!(figure.to_string(), "5.1 of 8 GB");
            assert!(!explanation.as_str().is_empty());
        }
        GroveMemoryUse::Unlimited { .. } => panic!("rust should have an 8 GB limit"),
    }
    let work = page
        .groves
        .iter()
        .find(|g| g.key.as_str() == "work")
        .unwrap();
    match work.usage.as_ref().unwrap() {
        GroveMemoryUse::Unlimited {
            used, explanation, ..
        } => {
            assert_eq!(used.to_string(), "800 MB");
            assert!(!explanation.as_str().is_empty());
        }
        GroveMemoryUse::Limited { .. } => panic!("work should have no limit"),
    }
}

#[test]
fn mn2_missing_zram_and_missing_pressure_stay_absent_while_measured_none_stays_none() {
    let mut r = fixtures::memory_building().unwrap();
    r.memory.zram = None;
    r.memory.swap = Some(Swap {
        total: Bytes::new(16_000_000_000),
        free: Bytes::new(16_000_000_000),
    });
    r.memory.pressure = None;
    let page = overview(&r).memory_page.unwrap();
    assert!(page.figures.compressed_swap.is_none());
    assert!(page.figures.pressure.is_none());

    // Measured Pressure::None is distinct from missing pressure file.
    r.memory.pressure = Some(Pressure::None);
    assert_eq!(
        overview(&r).memory_page.unwrap().figures.pressure,
        Some(MemoryPressure::None)
    );

    // Non-zero pressure formats as a percentage.
    r.memory.pressure = Some(Pressure::Some(CpuLoad::new(1_250)));
    assert_eq!(
        overview(&r).memory_page.unwrap().figures.pressure,
        Some(MemoryPressure::Some(Percent::from_tenths(125)))
    );

    // Zram present without swap still displays compressed size.
    r.memory.zram = Some(Zram {
        stored: Bytes::new(900_000_000),
        compressed: Bytes::new(300_000_000),
    });
    r.memory.swap = None;
    let z = overview(&r)
        .memory_page
        .unwrap()
        .figures
        .compressed_swap
        .unwrap();
    assert_eq!(z.compressed.to_string(), "300 MB");
    assert!(z.swap_total.is_none());
}

#[test]
fn partial_sources_and_discrepancies_reset_split_and_never_scale_up() {
    let mut r = fixtures::memory_building().unwrap();
    let mut minute = MemoryMinute::default();
    let accounts = r.accounts();
    minute.record(&r, &accounts);
    assert!(minute.split.is_some());
    assert!(minute.in_use.is_some());

    // Drop one app's cgroup counter so the split is partial.
    r.cgroups
        .cgroups
        .retain(|c| c.path != CgroupPath::parse("/apps/chrome").unwrap());
    let partial_accounts = r.accounts();
    minute.record(&r, &partial_accounts);
    // Split must reset (never scaled up); whole-machine trace stays valid.
    assert!(minute.split.is_none());
    assert_eq!(minute.in_use.as_ref().unwrap().len(), 2);

    // Changing machine total resets both traces so old fractions are never mixed.
    r.memory.total = Bytes::new(64_000_000_000);
    let resized_accounts = r.accounts();
    minute.record(&r, &resized_accounts);
    assert_eq!(minute.in_use.as_ref().unwrap().len(), 1);
    assert!(minute.split.is_none());

    // Inconsistent reading (available > total) resets everything.
    r.memory.available = Bytes::new(r.memory.total.get() + 1);
    minute.record(&r, &r.accounts());
    assert!(minute.in_use.is_none());
    assert!(minute.split.is_none());
}

#[test]
fn unavailable_groves_drops_limits_and_split_without_dropping_apps() {
    let mut r = fixtures::memory_building().unwrap();
    r.groves = Directory::from_port(&FakeGroves::unavailable());
    let mut minute = MemoryMinute::default();
    minute.record(&r, &r.accounts());
    r.memory_minute = minute;

    let page = overview(&r).memory_page.unwrap();
    assert!(page.groves.is_empty());
    assert_eq!(
        page.groves_empty.as_ref().unwrap().title.as_str(),
        "Groves is unavailable"
    );
    // Stacked split is absent when Groves is unavailable; whole-machine trace stays.
    let chart = page.chart.unwrap();
    assert!(chart.split.is_none());
    assert_eq!(chart.total.lines[0].series.points.len(), 1);
    // Host apps remain ranked by charged bytes.
    assert!(page.users.iter().any(|u| u.row.title.as_str() == "Chrome"));
}

#[test]
fn grove_memory_uses_cgroup_memory_current_not_sum_of_processes() {
    let mut r = fixtures::memory_building().unwrap();
    let rust_path = r.groves.running[&GroveKey::new("rust")].cgroup.clone();
    // Change cgroup memory.current independently of process RSS.
    r.cgroups
        .cgroups
        .iter_mut()
        .find(|c| c.path == rust_path)
        .unwrap()
        .usage
        .memory = Bytes::new(6_400_000_000);
    let page = overview(&r).memory_page.unwrap();
    let rust = page
        .groves
        .iter()
        .find(|g| g.key.as_str() == "rust")
        .unwrap();
    match rust.usage.as_ref().unwrap() {
        GroveMemoryUse::Limited { used, figure, .. } => {
            assert_eq!(used.to_string(), "6.4 GB");
            assert_eq!(figure.to_string(), "6.4 of 8 GB");
        }
        GroveMemoryUse::Unlimited { .. } => panic!("expected limited grove"),
    }
    let ranked_rust = page
        .users
        .iter()
        .find(|u| u.row.title.as_str() == "rust")
        .unwrap();
    assert_eq!(ranked_rust.charged, Bytes::new(6_400_000_000));
}
