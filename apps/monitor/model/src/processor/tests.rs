use super::*;
use crate::{fixtures, overview};
use alder_proc::machine::CoreSet;
use proptest::prelude::*;

#[test]
fn processor_building_has_the_minute_five_figures_and_six_marks() {
    let r = fixtures::named("processor-building")
        .unwrap()
        .readings
        .unwrap();
    let view = overview(&r);
    let detail = view.cpu_page.unwrap();
    assert_eq!(detail.processes, 214);
    assert_eq!(detail.threads, Some(2816));
    assert_eq!(view.processor.busy.unwrap().to_string(), "58%");
    assert_eq!(view.processor.speed.unwrap().get(), 4100);
    assert_eq!(detail.max_speed.unwrap().get(), 5100);
    assert_eq!(view.processor.temperature.unwrap().get(), 71000);
    assert_eq!(view.footer.uptime.unwrap().to_string(), "2 days");
    assert_eq!(detail.uptime.unwrap().to_string(), "2 days 4 h");
    assert_eq!(detail.grid.columns, 6);
    assert_eq!(detail.grid.cores.len(), 12);
    for (i, core) in detail.grid.cores.iter().enumerate() {
        assert_eq!(core.mark.is_some(), i < 6);
        assert!(!core.history.points.is_empty());
    }
    assert_eq!(
        detail
            .bands
            .iter()
            .map(|b| (b.series.name.as_str(), b.load.to_string()))
            .collect::<Vec<_>>(),
        [
            ("rust", "50%".into()),
            ("Apps", "6%".into()),
            ("System", "2%".into())
        ]
    );
    assert_eq!(r.processor.history.len(), Range::Minute.capacity());
    for (i, total) in r.processor.history.iter().enumerate() {
        assert_eq!(
            detail
                .bands
                .iter()
                .map(|b| b.series.points[i].get())
                .sum::<u16>(),
            total.get()
        );
    }
}

#[test]
fn quota_is_not_affinity_and_missing_or_full_sets_do_not_mark_cores() {
    let mut r = fixtures::processor_building().unwrap();
    let path = r.groves.running[&GroveKey::new("rust")].cgroup.clone();
    for set in [vec![], (0..12).collect(), vec![0, 12]] {
        r.processor
            .minute
            .cpusets
            .insert(path.clone(), CoreSet::new(set));
        let page = overview(&r).cpu_page.unwrap();
        assert!(page.grid.cores.iter().all(|c| c.mark.is_none()));
    }
    r.processor.minute.cpusets.remove(&path);
    let page = overview(&r).cpu_page.unwrap();
    assert!(matches!(page.affinity, Some(Affinity::Quota { .. })));
    assert!(page.grid.cores.iter().all(|c| c.mark.is_none()));
    r.processor
        .minute
        .cpusets
        .insert(path, CoreSet::new(vec![1, 3]));
    let page = overview(&r).cpu_page.unwrap();
    assert_eq!(
        page.grid
            .cores
            .iter()
            .filter(|c| c.mark.is_some())
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        ["Core 2", "Core 4"]
    );
}

#[test]
fn unrestricted_quota_requires_both_effective_sets() {
    let mut r = fixtures::processor_building().unwrap();
    let path = r.groves.running[&GroveKey::new("rust")].cgroup.clone();
    let root = CgroupPath::root();
    let all = CoreSet::new((0..12).collect());
    let subset = CoreSet::new((0..6).collect());
    for (host, grove, confirmed) in [
        (Some(&all), Some(&all), true),
        (Some(&all), None, false),
        (None, Some(&subset), false),
        (None, Some(&all), false),
        (None, None, false),
    ] {
        let sets = &mut r.processor.minute.cpusets;
        sets.clear();
        if let Some(set) = host {
            sets.insert(root.clone(), set.clone());
        }
        if let Some(set) = grove {
            sets.insert(path.clone(), set.clone());
        }
        let page = r.cpu_page().unwrap();
        assert_eq!(page.grid.cores.len(), 12);
        assert!(
            page.grid
                .cores
                .iter()
                .all(|c| c.mark.is_none() && !c.label.as_str().contains("rust"))
        );
        assert!(
            matches!(page.affinity, Some(Affinity::Quota { all_cores_confirmed, .. }) if all_cores_confirmed == confirmed)
        );
    }
}

proptest! {
    #[test]
    fn stack_top_is_machine_use_at_every_tick(samples in prop::collection::vec((0u16..=1000, 0u64..=1000, 0u64..=1000),1..125)) {
        let mut r = fixtures::overview_building().unwrap();
        let mut accounts = r.accounts();
        let mut minute = ProcessorMinute::default();
        let mut totals = Vec::new();
        for (busy, grove, app) in samples {
            r.processor.busy = Permille::new(busy).ok();
            let busy = u64::from(busy);
            let used = busy * 120;
            let grove = used * grove / 1000;
            let app = (used - grove) * app / 1000;
            for (key, t) in &mut accounts.totals {
                t.cpu = Some(alder_proc::CpuLoad::new(match key {
                    GroupKey::Grove(g) if g.as_str() == "rust" => grove,
                    GroupKey::App(a) if a.as_str() == "chrome" => app,
                    _ => 0,
                }));
            }
            minute.record_groups(&r, &accounts);
            totals.push(busy);
        }
        let stack = minute.stack.unwrap();
        let layers = stack.stacked();
        prop_assert_eq!(&layers.last().unwrap().1, &totals[totals.len().saturating_sub(60)..]);
    }
}

#[test]
fn overlapping_scopes_or_rates_above_the_machine_do_not_get_a_split() {
    let mut r = fixtures::overview_building().unwrap();
    r.processor.busy = Some(Permille::FULL);
    let mut minute = ProcessorMinute::default();
    minute.record_groups(&r, &r.accounts());
    assert!(minute.stack.is_some());
    r.processor.busy = Permille::new(100).ok();
    minute.record_groups(&r, &r.accounts());
    assert!(minute.stack.is_none());
    r.processor.busy = Some(Permille::FULL);
    let root = r.apps[&AppKey::new("chrome")].scopes.first().unwrap();
    let nested = CgroupPath::parse(&format!("{root}/child")).unwrap();
    let mut child = r.cgroups.lookup(root).unwrap().clone();
    child.path = nested.clone();
    r.cgroups.cgroups.push(child.clone());
    r.previous_cgroups.as_mut().unwrap().cgroups.push(child);
    r.apps
        .get_mut(&AppKey::new("vscode"))
        .unwrap()
        .scopes
        .insert(nested);
    minute.record_groups(&r, &r.accounts());
    assert!(minute.stack.is_none());
}

proptest! {
    #[test]
    fn only_a_nonempty_effective_subset_can_mark_a_core(ids in prop::collection::vec(0u32..15, 0..18)) {
        let mut r = fixtures::processor_building().unwrap();
        let path = r.groves.running[&GroveKey::new("rust")].cgroup.clone();
        let set = CoreSet::new(ids);
        r.processor.minute.cpusets.insert(path, set.clone());
        let subset = !set.is_empty() && set.len() < 12 && set.cores().iter().all(|id| *id < 12);
        let page = r.cpu_page().unwrap();
        for (id, core) in (0u32..).zip(page.grid.cores) {
            prop_assert_eq!(core.mark.is_some(), subset && set.cores().contains(&id));
        }
    }
}
