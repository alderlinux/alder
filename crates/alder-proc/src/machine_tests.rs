use proptest::prelude::*;

use crate::machine::*;
use crate::{
    Bytes, CgroupPath, Command, Millis, Pid, ProcError, ProcRecord, ProcSnapshot, ProcessRef,
    StartTime, Usage, conformance,
};

fn ct(busy: u64, total: u64) -> CoreTime {
    CoreTime {
        busy: Ticks::new(busy),
        total: Ticks::new(total),
    }
}

fn memory() -> MemoryReading {
    MemoryReading {
        total: Bytes::new(16 << 30),
        available: Bytes::new(8 << 30),
        cache: Bytes::new(2 << 30),
        swap: None,
        zram: None,
        pressure: None,
    }
}

fn reading(at: u64) -> MachineReading {
    MachineReading::new(
        Millis::new(at),
        ProcessorReading {
            total: ct(at, at * 2),
            cores: vec![ct(at, at * 2)],
            ..ProcessorReading::default()
        },
        memory(),
    )
}

fn proc_ref(pid: u32, start: u64) -> ProcessRef {
    ProcessRef::new(Pid::new(pid), StartTime::new(start))
}

fn snapshot(refs: &[ProcessRef]) -> ProcSnapshot {
    let records = refs
        .iter()
        .map(|p| ProcRecord {
            process: *p,
            parent: None,
            command: Command::new("x"),
            cgroup: CgroupPath::root(),
            usage: Usage::ZERO,
        })
        .collect();
    ProcSnapshot::new(Millis::new(0), records).unwrap()
}

#[test]
fn an_absent_source_is_none_not_zero() {
    let r = reading(1);
    assert!(r.storage.is_none() && r.graphics.is_none() && r.power.is_none());
    assert!(r.network.is_empty() && r.temperatures.is_empty());
    assert!(r.processor.speed.is_none() && r.processor.uptime.is_none());
    assert!(r.memory.pressure.is_none() && r.memory.zram.is_none());
}

#[test]
fn pressure_none_and_not_read_differ() {
    assert_ne!(Some(Pressure::None), None);
}

#[test]
fn temperature_range_edges() {
    assert!(Millidegrees::new(-40_000).is_some());
    assert!(Millidegrees::new(150_000).is_some());
    assert!(Millidegrees::new(-40_001).is_none());
    assert!(Millidegrees::new(150_001).is_none());
}

proptest! {
    #[test]
    fn millidegrees_only_in_range(raw in any::<i32>()) {
        match Millidegrees::new(raw) {
            Some(m) => prop_assert!((-40_000..=150_000).contains(&m.get())),
            None => prop_assert!(!(-40_000..=150_000).contains(&raw)),
        }
    }

    #[test]
    fn use_is_a_share_and_backwards_is_none(
        pb in any::<u64>(), pt in any::<u64>(), nb in any::<u64>(), nt in any::<u64>()
    ) {
        let got = use_between(ct(pb, pt), ct(nb, nt));
        if nb < pb || nt < pt || nt == pt {
            prop_assert!(got.is_none());
        } else {
            let g = got.unwrap().get();
            prop_assert!(g <= 10_000);
        }
    }

    #[test]
    fn use_of_a_busy_half(total in 1u64..1_000_000) {
        let got = use_between(ct(0, 0), ct(total * 2, total * 4));
        prop_assert_eq!(got.unwrap().get(), 5_000);
    }

    #[test]
    fn rates_are_none_when_a_counter_went_backwards(
        a in 0u64..(1 << 50), b in 0u64..(1 << 50), ms in 1u64..100_000
    ) {
        let mut p = reading(0);
        let mut n = reading(ms);
        p.storage = Some(StorageReading { read: Bytes::new(a), written: Bytes::new(a) });
        n.storage = Some(StorageReading { read: Bytes::new(b), written: Bytes::new(b) });
        p.network = vec![NetInterface { name: "e".into(), received: Bytes::new(a), sent: Bytes::new(a) }];
        n.network = vec![NetInterface { name: "e".into(), received: Bytes::new(b), sent: Bytes::new(b) }];
        let d = disk_rates(&p, &n).unwrap().unwrap();
        let i = network_rates(&p, &n).unwrap();
        prop_assert_eq!(i.len(), 1);
        if b < a {
            prop_assert!(d.read.is_none() && d.written.is_none());
            prop_assert!(i[0].received.is_none() && i[0].sent.is_none());
        } else {
            let want = u128::from(b - a) * 1000 / u128::from(ms);
            prop_assert_eq!(u128::from(d.read.unwrap().get()), want);
            prop_assert_eq!(u128::from(i[0].sent.unwrap().get()), want);
        }
    }
}

#[test]
fn rates_need_time_in_order() {
    assert_eq!(
        disk_rates(&reading(5), &reading(5)),
        Err(ProcError::ZeroElapsed)
    );
    assert_eq!(
        network_rates(&reading(9), &reading(5)),
        Err(ProcError::ZeroElapsed)
    );
}

#[test]
fn a_new_interface_has_no_rate_and_missing_storage_gives_none() {
    let p = reading(0);
    let mut n = reading(1000);
    n.network = vec![NetInterface {
        name: "wlan0".into(),
        received: Bytes::new(5),
        sent: Bytes::new(5),
    }];
    n.storage = Some(StorageReading::default());
    assert!(network_rates(&p, &n).unwrap().is_empty());
    assert_eq!(disk_rates(&p, &n), Ok(None));
}

#[test]
fn core_uses_by_index() {
    let p = ProcessorReading {
        cores: vec![ct(0, 100)],
        ..ProcessorReading::default()
    };
    let n = ProcessorReading {
        cores: vec![ct(50, 200), ct(1, 2)],
        ..ProcessorReading::default()
    };
    let u = core_uses(&p, &n);
    assert_eq!(u[0].unwrap().get(), 5_000);
    assert_eq!(u[1], None);
}

#[test]
fn mem_machine_is_scripted() {
    let mut m = MemMachine::default();
    assert_eq!(m.read(), Err(ProcError::Unavailable));
    m.push(reading(1));
    m.push(reading(2));
    m.fail_next(ProcError::Malformed);
    assert_eq!(m.read(), Err(ProcError::Malformed));
    assert_eq!(m.read().unwrap().at.get(), 1);
    assert_eq!(m.read().unwrap().at.get(), 2);
    assert_eq!(m.read().unwrap().at.get(), 2);
}

#[test]
fn conformance_accepts_a_good_script_and_rejects_bad_ones() {
    let procs = snapshot(&[proc_ref(10, 100)]);
    let mut ok = MemMachine::scripted(vec![reading(1), reading(2)]);
    assert_eq!(conformance::machine(&mut ok, &procs), Ok(()));

    let mut back = MemMachine::scripted(vec![reading(2), reading(1)]);
    assert!(conformance::machine(&mut back, &procs).is_err());

    let mut a = reading(1);
    let mut b = reading(2);
    a.network = vec![NetInterface {
        name: "e".into(),
        received: Bytes::new(9),
        sent: Bytes::new(9),
    }];
    b.network = vec![NetInterface {
        name: "e".into(),
        received: Bytes::new(1),
        sent: Bytes::new(9),
    }];
    let mut dec = MemMachine::scripted(vec![a, b]);
    assert!(conformance::machine(&mut dec, &procs).is_err());

    let mut c = reading(1);
    let mut d = reading(2);
    c.processor.cores = vec![ct(5, 10)];
    d.processor.cores = vec![ct(4, 10)];
    let mut dc = MemMachine::scripted(vec![c, d]);
    assert!(conformance::machine(&mut dc, &procs).is_err());
}

fn gfx(clients: Vec<GraphicsClient>) -> GraphicsReading {
    GraphicsReading {
        driver: "amdgpu".into(),
        device: None,
        usage: GpuUse::Percent(Percent::new(10).unwrap()),
        memory_used: None,
        memory_total: None,
        memory_shared: false,
        speed: None,
        clients,
    }
}

#[test]
fn graphics_clients_never_name_a_reused_pid() {
    let procs = snapshot(&[proc_ref(10, 100)]);
    let client = |p| GraphicsClient {
        process: p,
        busy: Nanos::new(1),
        memory: None,
    };
    let mut r = reading(1);
    // A client the snapshot omits is fine; one with the same pid and another start is not.
    r.graphics = Some(gfx(vec![
        client(proc_ref(10, 100)),
        client(proc_ref(11, 5)),
    ]));
    assert_eq!(
        conformance::machine(&mut MemMachine::new(r.clone()), &procs),
        Ok(())
    );
    r.graphics = Some(gfx(vec![client(proc_ref(10, 101))]));
    assert!(conformance::machine(&mut MemMachine::new(r), &procs).is_err());
}

#[test]
fn details_default_to_nothing_known() {
    use crate::{Cgroups, MemCgroups, MemProcs, Procs};
    let mut p = MemProcs::new(snapshot(&[]));
    assert!(p.details().unwrap().is_empty());
    let mut c = MemCgroups::default();
    assert!(c.cpusets().unwrap().is_empty());
    let mut d = ProcessDetails::new();
    d.insert(
        proc_ref(1, 1),
        ProcessDetail {
            owner: Uid::new(1000),
            threads: 3,
        },
    );
    p.set_details(d);
    assert_eq!(p.details().unwrap().len(), 1);
    assert_eq!(CoreSet::new(vec![3, 1, 3]).cores(), &[1, 3]);
}
