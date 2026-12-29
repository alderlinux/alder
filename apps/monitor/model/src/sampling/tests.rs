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
        details: Default::default(),
        cpusets: Default::default(),
        groves: Default::default(),
        viewer: None,
        owner_names: Default::default(),
        battery: None,
        power_profile: None,
        wifi: None,
        folders: Default::default(),
        drives: Vec::new(),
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
        state: crate::BatteryState::OnBattery,
        left: None,
        health: None,
        charge_limit: None,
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

#[test]
fn processor_rates_are_per_core_and_detail_needs_the_original_process() {
    use alder_proc::machine::{
        CoreSet, Megahertz, Millidegrees, ProcessDetail, Sensor, Temperature, Uid,
    };
    let synthetic = |tick: u64| {
        let mut s = scoped([tick * 1000, tick * 150, tick * 200, 0, 0, 0, 0]);
        s.machine.processor.cores = [60, 90]
            .map(|load| CoreTime {
                busy: Ticks::new(tick * load),
                total: Ticks::new(tick * 100),
            })
            .into();
        s.cpusets
            .insert(CgroupPath::root(), CoreSet::new(vec![0, 3]));
        for p in s.processes.records() {
            s.details.insert(
                p.process,
                ProcessDetail {
                    owner: Uid::new(42),
                    threads: 5,
                },
            );
        }
        s
    };
    let mut sampler = Sampler::default();
    let initial = sampler.step(Some(synthetic(1))).unwrap().cpu_page.unwrap();
    assert!(initial.grid.cores.is_empty() && initial.bands.is_empty());
    let mut measured = synthetic(2);
    measured.machine.processor.speed = Some(Megahertz::new(2800));
    measured.machine.processor.max_speed = Some(Megahertz::new(4600));
    measured.machine.temperatures = [Sensor::Graphics, Sensor::Processor]
        .into_iter()
        .zip([-40000, 150000])
        .map(|(sensor, t)| Temperature {
            sensor,
            value: Millidegrees::new(t).unwrap(),
        })
        .collect();
    let view = sampler.step(Some(measured)).unwrap();
    assert_eq!(view.processor.temperature.unwrap().get(), 150000);
    assert_eq!(view.processor.speed.unwrap().get(), 2800);
    let page = view.cpu_page.unwrap();
    assert_eq!(page.threads, Some(10));
    assert_eq!(page.max_speed.unwrap().get(), 4600);
    assert_eq!(page.grid.cores[0].load.as_str(), "60%");
    assert_eq!(page.grid.cores[1].name.as_str(), "Core 4");
    assert_eq!(page.grid.cores[1].load.as_str(), "90%");
    assert_eq!(
        page.bands
            .iter()
            .map(|b| (b.series.name.as_str(), b.load.tenths()))
            .collect::<Vec<_>>(),
        [("Apps", 500), ("Other", 250)]
    );
    let mut torn = synthetic(3);
    let (mut process, detail) = torn.details.pop_first().unwrap();
    process.start = StartTime::new(2);
    torn.details.insert(process, detail);
    torn.machine.processor.cores[0].busy = Ticks::new(0);
    torn.scopes = None;
    let view = sampler.step(Some(torn)).unwrap();
    assert!(view.processor.temperature.is_none() && view.processor.speed.is_none());
    assert!(view.processor.chart.is_some());
    let page = view.cpu_page.unwrap();
    assert!(page.threads.is_none() && page.bands.is_empty() && page.max_speed.is_none());
    assert_eq!(page.grid.cores.len(), 1);
    assert_eq!(page.grid.cores[0].history.points.len(), 2);
    assert!(sampler.step(None).is_none());
    assert!(
        sampler
            .step(Some(synthetic(5)))
            .unwrap()
            .cpu_page
            .unwrap()
            .grid
            .cores
            .is_empty()
    );
}

#[test]
fn a_live_process_is_named_without_its_arguments() {
    let mut sample = scoped(TAPE[0]);
    let mut records = sample.processes.records().to_vec();
    for record in &mut records {
        record.command = Command::new("/usr/bin/helper --token=s3cret");
    }
    sample.processes = ProcSnapshot::new(sample.processes.at(), records).unwrap();
    let mut sampler = Sampler::default();
    sampler.step(Some(sample));
    let kept = &sampler.previous.as_ref().unwrap().1;
    assert!(!kept.records().is_empty());
    assert!(
        kept.records()
            .iter()
            .all(|r| r.command.as_str() == "helper")
    );
}

#[test]
fn each_connection_keeps_its_own_history_and_loses_it_on_reset_or_removal() {
    let mut sampler = Sampler::default();
    let tick = |sampler: &mut Sampler, row: usize, extra: Option<(u64, u64)>| {
        let mut s = observation(TAPE[row]);
        for (name, received) in [("wlan0", extra.map(|e| e.0)), ("veth9", extra.map(|e| e.1))] {
            if let Some(received) = received {
                s.machine.network.push(NetInterface {
                    name: name.into(),
                    received: Bytes::new(received),
                    sent: Bytes::new(received),
                });
            }
        }
        s.wifi = Some("Fen".into());
        let page = sampler.step(Some(s)).unwrap().network_page.unwrap();
        page.links
    };
    let link = |links: &[crate::network::LinkView], name: &str| {
        links.iter().find(|l| l.interface == name).cloned()
    };
    tick(&mut sampler, 0, Some((100, 100)));
    let links = tick(&mut sampler, 1, Some((10_100, 200)));
    let wifi = link(&links, "wlan0").unwrap();
    assert_eq!(wifi.name.as_str(), "Fen");
    assert!(wifi.down.is_some());
    assert!(link(&links, "veth9").is_none(), "plumbing");
    assert_eq!(link(&links, "test").unwrap().name.as_str(), "test");
    // The counter went back: no figure, no history, and the other keeps its own.
    let links = tick(&mut sampler, 2, Some((50, 300)));
    let wifi = link(&links, "wlan0").unwrap();
    assert!(wifi.down.is_none() && wifi.chart.is_none());
    assert!(link(&links, "test").unwrap().chart.is_some());
    // Gone, then back: it starts again.
    assert!(link(&tick(&mut sampler, 3, None), "wlan0").is_none());
}
