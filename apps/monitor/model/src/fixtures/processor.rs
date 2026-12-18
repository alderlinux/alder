//! 14d: the drawing's one-minute traces and independent hardware readings.
use super::*;
use alder_proc::{
    GroupKey,
    machine::{CoreSet, ProcessDetail, Uid},
    series::{Range, Series, StackedSeries},
};

/// A build and a genuinely narrower effective cpuset, not just a CPU quota.
pub fn processor_building() -> Option<Readings> {
    let mut r = apps::tree(true)?;
    let rust = GroveKey::new("rust");
    let mut groups = MemCgroups::new(r.cgroups.clone());
    groups.set_cpusets(BTreeMap::from([
        (CgroupPath::root(), CoreSet::new((0..12).collect())),
        (
            r.groves.running.get(&rust)?.cgroup.clone(),
            CoreSet::new((0..6).collect()),
        ),
    ]));
    let mut processes = MemProcs::new(r.processes.clone());
    processes.set_details(
        r.processes
            .records()
            .iter()
            .enumerate()
            .map(|(i, p)| {
                (
                    p.process,
                    ProcessDetail {
                        owner: Uid::new(1000),
                        threads: if i < 34 { 14 } else { 13 },
                    },
                )
            })
            .collect(),
    );
    let cpu = &mut r.processor;
    cpu.uptime = Some(Millis(187_200_000));
    cpu.minute.max_speed = Some(Megahertz::new(5100));
    cpu.minute.threads = crate::processor::thread_total(&r.processes, &processes.details().ok()?);
    cpu.minute.cpusets = groups.cpusets().ok()?;
    cpu.minute.annotation = Some(Text::new("08:10 · cargo build started"));
    cpu.history.clear();
    let mut stack = StackedSeries::new(Range::Minute);
    for [grove, apps, system] in charts::PROCESSOR {
        stack.tick(&[
            (GroupKey::Grove(rust.clone()), u64::from(grove)),
            (GroupKey::Grove(GroveKey::new("work")), 0),
            (GroupKey::App(AppKey::new("Apps")), u64::from(apps)),
            (GroupKey::System, u64::from(system)),
        ]);
        cpu.history
            .push(Permille::new(grove.checked_add(apps)?.checked_add(system)?).ok()?);
    }
    cpu.history.push(cpu.busy?);
    cpu.minute.stack = Some(stack);
    for samples in charts::CORES {
        let mut trace = Series::new(Range::Minute);
        for point in samples {
            trace.push(u64::from(point).saturating_mul(100));
        }
        cpu.minute.cores.push(trace);
    }
    // The last tick uses the process tree’s own cgroup counters, just like a poll.
    let mut minute = std::mem::take(&mut cpu.minute);
    minute.record_groups(&r, &r.accounts());
    r.processor.minute = minute;
    Some(r)
}
