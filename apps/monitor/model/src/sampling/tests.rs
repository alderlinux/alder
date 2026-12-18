use super::*;
use alder_apps::{Apps, FakeApps, IconName};
use alder_domain::AppId;
use alder_proc::machine::{
    CoreTime, MemoryReading, NetInterface, ProcessorReading, StorageReading, Ticks,
};
use alder_proc::{
    CgroupRecord, Command, CpuMicros, Millis, Pid, ProcRecord, ProcessRef, StartTime, Usage,
};
use alder_view::Trailing;
use proptest::prelude::*;

// Development machine, 18 Dec. Monotonic ms, busy and total ticks from
// /proc/stat, MemAvailable, Cached, non-loopback rx and tx bytes. No paths,
// command lines, user identities or interface names in the recording.
const TAPE: [[u64; 7]; 4] = [
    [
        1,
        12446759,
        432198244,
        44370653184,
        31398105088,
        5973973657,
        4087886635,
    ],
    [
        1003,
        12448990,
        432201459,
        43663822848,
        31436648448,
        5974040436,
        4087887781,
    ],
    [
        2006,
        12451935,
        432204770,
        44067139584,
        31500652544,
        5974040568,
        4087887913,
    ],
    [
        3007,
        12454807,
        432208035,
        44060471296,
        31573106688,
        5974042801,
        4087888177,
    ],
];

fn observation([ms, busy, total, available, cache, rx, tx]: [u64; 7]) -> Sample {
    let at = Millis::new(ms);
    let mut machine = MachineReading::new(
        at,
        ProcessorReading {
            total: CoreTime {
                busy: Ticks::new(busy),
                total: Ticks::new(total),
            },
            cores: vec![CoreTime::default(); 32],
            ..Default::default()
        },
        MemoryReading {
            total: Bytes::new(50_511_118_336),
            available: Bytes::new(available),
            cache: Bytes::new(cache),
            swap: None,
            zram: None,
            pressure: None,
        },
    );
    machine.network.push(NetInterface {
        name: "test".into(),
        received: Bytes::new(rx),
        sent: Bytes::new(tx),
    });
    Sample {
        machine,
        processes: ProcSnapshot::new(at, vec![]).unwrap(),
        scopes: None,
        groves: Default::default(),
        battery: None,
        capacity: None,
        now: Timestamp::from_millis(ms),
    }
}

#[test]
fn replay_recorded_machine_snapshots() {
    let mut sampler = Sampler::default();
    let [first, second, third, last] =
        TAPE.map(|row| sampler.step(Some(observation(row))).unwrap());
    assert!(first.processor.busy.is_none());
    assert!(first.network.unwrap().down.is_none());
    assert!(first.laptop.battery.is_none() && first.graphics.is_none());
    assert_eq!(second.processor.busy.unwrap().to_string(), "69.3%");
    assert_eq!(second.memory.in_use.unwrap().to_string(), "6.8 GB");
    assert_eq!(
        second.network.unwrap().down.unwrap().to_string(),
        "66.6 KB/s"
    );
    assert_eq!(third.processor.busy.unwrap().to_string(), "88.9%");
    let chart = last.processor.chart.unwrap();
    assert_eq!(
        chart.lines[0]
            .series
            .points
            .iter()
            .map(|p| p.get())
            .collect::<Vec<_>>(),
        [693, 889, 879]
    );
    let traffic = last.network.unwrap().chart.unwrap();
    assert_eq!(traffic.lines.len(), 2);
    assert!(traffic.lines[1].dashed);
    assert_eq!(traffic.lines[0].series.points[0].get(), 1000);
}

// Overlay synthetic identities on the tape. Two launches, one with a
// nested process. Use actual cgroup counters rather than process RSS.
fn scoped(row: [u64; 7]) -> Sample {
    let mut s = observation(row);
    let at = s.machine.at;
    let mut records = Vec::new();
    let mut scopes = Vec::new();
    for id in 1..=2 {
        let path = format!("/user.slice/app-flatpak-org.example.Draw-{id}.scope");
        records.push(ProcRecord {
            process: ProcessRef::new(Pid::new(id), StartTime::new(1)),
            parent: None,
            command: Command::new("helper"),
            cgroup: CgroupPath::parse(&format!("{path}/child")).unwrap(),
            usage: Usage::ZERO,
        });
        scopes.push(CgroupRecord {
            path: CgroupPath::parse(&path).unwrap(),
            processes: 1,
            usage: Usage {
                cpu: CpuMicros::new(at.get() * 500),
                memory: Bytes::new(300_000_000),
                ..Usage::ZERO
            },
        });
    }
    s.processes = ProcSnapshot::new(at, records).unwrap();
    s.scopes = Some(CgroupSnapshot {
        at,
        cgroups: scopes,
    });
    s.machine.storage = Some(StorageReading {
        read: Bytes::new(at.get() * 1000),
        written: Bytes::new(at.get() * 2000),
    });
    s.capacity = Some((Bytes::new(2_000_000_000), Bytes::new(4_000_000_000)));
    s.battery = Some(Battery {
        level: Permille::new(760).unwrap(),
        left: None,
    });
    s
}

#[test]
fn two_scopes_one_catalogue_row_and_no_stale_rates_after_loss() {
    let mut entry = AppEntry::new(AppId::new("org.example.Draw"), "Draw & Paint");
    entry.icon = IconName::new("org.example.Draw");
    let apps = FakeApps::with_entries(vec![entry]);
    let mut sampler = Sampler::default();
    sampler.catalogue(apps.list().unwrap(), None);
    let initial = sampler.step(Some(scoped(TAPE[0]))).unwrap();
    assert!(initial.consumers.unwrap().using_most[0].processor.is_none());
    let next = sampler.step(Some(scoped(TAPE[1]))).unwrap();
    let rows = next.consumers.unwrap().using_most;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.title.as_str(), "Draw & Paint");
    assert_eq!(
        row.desktop_icon.as_ref().unwrap().as_str(),
        "org.example.Draw"
    );
    assert_eq!(row.processor.as_ref().unwrap().text.as_str(), "3.1%");
    assert_eq!(row.memory.as_ref().unwrap().text.as_str(), "600 MB");
    assert_eq!(next.laptop.storage.unwrap().to_string(), "2 of 4 GB");
    assert_eq!(next.laptop.battery.unwrap().level.to_string(), "76%");
    let nav = next.sidebar.unwrap();
    let disk = nav
        .sections()
        .iter()
        .flat_map(|s| &s.rows)
        .find(|r| r.title.as_str() == "Storage")
        .unwrap();
    assert!(matches!(&disk.trailing, Trailing::Text(t) if t.as_str()=="3 MB/s"));
    let mut absent = scoped(TAPE[2]);
    absent.scopes = None;
    let missing = sampler.step(Some(absent)).unwrap();
    let missing = &missing.consumers.unwrap().using_most[0];
    assert!(missing.processor.is_none() && missing.memory.is_none());
    let restored = sampler.step(Some(scoped(TAPE[3]))).unwrap();
    assert!(
        restored.consumers.unwrap().using_most[0]
            .processor
            .is_none()
    );
}

#[test]
fn reordered_interfaces_sum_but_hotplug_and_late_polls_restart() {
    let mut sampler = Sampler::default();
    let mut start = observation(TAPE[0]);
    let mut next = observation(TAPE[1]);
    for sample in [&mut start, &mut next] {
        sample.machine.network.push(NetInterface {
            name: "second".into(),
            received: Bytes::new(sample.machine.at.get() * 100),
            sent: Bytes::new(0),
        });
    }
    next.machine.network.reverse();
    assert!(sampler.step(Some(start)).is_some());
    let net = sampler.step(Some(next)).unwrap().network.unwrap();
    assert_eq!(net.down.unwrap().to_string(), "167 KB/s");
    let plug = sampler.step(Some(observation(TAPE[2]))).unwrap();
    assert!(plug.network.unwrap().chart.is_none());
    let mut late = observation(TAPE[3]);
    late.machine.at = Millis::new(6_000);
    let view = sampler.step(Some(late)).unwrap();
    assert!(view.network.unwrap().chart.is_none() && view.processor.busy.is_none());
}

proptest! {
    #[test]
    fn interrupted_traces_restart_without_an_invented_point(gap in any::<bool>(), busy in 0u64..12_446_759, rx in 0u64..5_973_973_657) {
        let mut sampler = Sampler::default();
        for row in TAPE.iter().take(2) { prop_assert!(sampler.step(Some(observation(*row))).is_some()); }
        let mut reset = TAPE[2];
        if gap { prop_assert!(sampler.step(None).is_none()); } else {reset[1]=busy;reset[5]=rx;}
        let view = sampler.step(Some(observation(reset))).unwrap();
        prop_assert!(view.processor.busy.is_none() && view.processor.chart.is_none());
        prop_assert!(view.network.unwrap().down.is_none());
        let last = sampler.step(Some(observation(TAPE[3]))).unwrap();
        prop_assert_eq!(last.processor.chart.unwrap().lines[0].series.points.len(),1);
        prop_assert_eq!(last.network.unwrap().chart.unwrap().lines[0].series.points.len(),1);
    }
}
