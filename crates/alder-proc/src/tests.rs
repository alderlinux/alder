use super::*;
use proptest::prelude::*;

fn cg(text: &str) -> CgroupPath {
    CgroupPath::parse(text).unwrap()
}

fn usage(cpu: u64, mem: u64) -> Usage {
    Usage {
        cpu: CpuMicros::new(cpu),
        memory: Bytes::new(mem),
        ..Usage::ZERO
    }
}

fn rec(pid: u32, start: u64, cgroup: &str, u: Usage) -> ProcRecord {
    ProcRecord {
        process: ProcessRef::new(Pid::new(pid), StartTime::new(start)),
        parent: None,
        command: Command::new("cmd"),
        cgroup: cg(cgroup),
        usage: u,
    }
}

fn snap(at: u64, records: Vec<ProcRecord>) -> ProcSnapshot {
    ProcSnapshot::new(Millis::new(at), records).unwrap()
}

const SLICE: &str = "/user.slice/user-1000.slice/user@1000.service";

fn app(id: &str, unit: &str) -> AppScope {
    AppScope {
        app: AppKey::new(id),
        cgroup: cg(&format!("{SLICE}/app.slice/{unit}")),
    }
}

fn grove(id: &str) -> GroveCgroup {
    GroveCgroup {
        grove: GroveKey::new(id),
        cgroup: cg(&format!("{SLICE}/user.slice/libpod-{id}.scope")),
    }
}

#[test]
fn cgroup_paths_parse_and_compare_by_segment() {
    assert_eq!(cg("/").to_string(), "/");
    assert_eq!(cg("/a/b/").to_string(), "/a/b");
    assert_eq!(CgroupPath::parse("a"), Err(CgroupPathError::NotAbsolute));
    assert_eq!(
        CgroupPath::parse("/a//b"),
        Err(CgroupPathError::EmptySegment)
    );
    assert!(cg("/a/b").starts_with(&cg("/a")));
    assert!(!cg("/ab").starts_with(&cg("/a")));
    assert!(cg("/a").starts_with(&CgroupPath::root()));
}

#[test]
fn duplicate_processes_are_refused() {
    let r = rec(1, 1, "/", Usage::ZERO);
    assert_eq!(
        ProcSnapshot::new(Millis::new(0), vec![r.clone(), r.clone()]),
        Err(ProcError::DuplicateProcess(r.process))
    );
    // The same pid with another start time is another process.
    assert!(ProcSnapshot::new(Millis::new(0), vec![r, rec(1, 2, "/", Usage::ZERO)]).is_ok());
}

#[test]
fn a_grove_is_attributed_by_cgroup_and_lists_what_runs_in_it() {
    let firefox = app(
        "org.mozilla.firefox",
        "app-gnome-org.mozilla.firefox-100.scope",
    );
    let dev = grove("dev");
    let g = format!("{SLICE}/user.slice/libpod-dev.scope");
    let s = snap(
        0,
        vec![
            rec(1, 1, "/system.slice/sshd.service", usage(5, 10)),
            rec(
                2,
                1,
                &format!("{SLICE}/app.slice/app-gnome-org.mozilla.firefox-100.scope"),
                usage(7, 100),
            ),
            rec(3, 1, &g, usage(1, 20)),
            rec(4, 1, &format!("{g}/sub/inner.scope"), usage(2, 30)),
            // An app started inside the grove counts under the grove, not as the system.
            rec(5, 1, &format!("{g}/app.slice/app-code.scope"), usage(4, 40)),
        ],
    );
    let groups = attribute(&s, &[firefox], &[dev]).unwrap();
    let grove_group = groups.get(&GroupKey::Grove(GroveKey::new("dev"))).unwrap();
    assert_eq!(
        grove_group.members.len(),
        3,
        "the grove lists its processes"
    );
    assert_eq!(grove_group.usage, usage(7, 90));
    let apps = groups
        .get(&GroupKey::App(AppKey::new("org.mozilla.firefox")))
        .unwrap();
    assert_eq!(apps.usage, usage(7, 100));
    let system = groups.get(&GroupKey::System).unwrap();
    assert_eq!(system.members.len(), 1);
    assert_eq!(groups.total(), s.total());
    let keys: Vec<_> = groups.groups.iter().map(|g| g.key.clone()).collect();
    assert_eq!(
        keys,
        [
            GroupKey::App(AppKey::new("org.mozilla.firefox")),
            GroupKey::Grove(GroveKey::new("dev")),
            GroupKey::System
        ]
    );
}

#[test]
fn a_stopped_grove_is_an_empty_group_and_the_deepest_scope_wins() {
    let outer = AppScope {
        app: AppKey::new("outer"),
        cgroup: cg("/a"),
    };
    let inner = AppScope {
        app: AppKey::new("inner"),
        cgroup: cg("/a/b"),
    };
    let same = GroveCgroup {
        grove: GroveKey::new("g"),
        cgroup: cg("/a/b"),
    };
    let idle = GroveCgroup {
        grove: GroveKey::new("idle"),
        cgroup: cg("/z"),
    };
    let s = snap(
        0,
        vec![
            rec(1, 1, "/a/b/c", usage(1, 1)),
            rec(2, 1, "/a/x", usage(1, 1)),
        ],
    );
    let groups = attribute(&s, &[outer, inner], &[same, idle]).unwrap();
    assert_eq!(
        groups
            .group_of(ProcessRef::new(Pid::new(1), StartTime::new(1)))
            .map(|g| g.key.clone()),
        Some(GroupKey::Grove(GroveKey::new("g"))),
        "a tie goes to the grove"
    );
    assert_eq!(
        groups
            .group_of(ProcessRef::new(Pid::new(2), StartTime::new(1)))
            .map(|g| g.key.clone()),
        Some(GroupKey::App(AppKey::new("outer")))
    );
    assert!(
        groups
            .get(&GroupKey::Grove(GroveKey::new("idle")))
            .unwrap()
            .members
            .is_empty()
    );
}

#[test]
fn attribution_overflow_is_an_error() {
    let big = usage(u64::MAX, 0);
    let s = snap(0, vec![rec(1, 1, "/", big), rec(2, 1, "/", usage(1, 0))]);
    assert_eq!(attribute(&s, &[], &[]), Err(ProcError::Overflow));
}

#[test]
fn app_units_name_their_app() {
    let id = |u: &str| app_from_unit(u).map(|a| a.as_str().to_owned());
    assert_eq!(
        id("app-gnome-org.gnome.Nautilus-4821.scope").as_deref(),
        Some("org.gnome.Nautilus")
    );
    assert_eq!(
        id("app-flatpak-org.mozilla.firefox-9.scope").as_deref(),
        Some("org.mozilla.firefox")
    );
    assert_eq!(
        id("app-org.kde.okular@a1b2.service").as_deref(),
        Some("org.kde.okular")
    );
    assert_eq!(id("app-firefox.service").as_deref(), Some("firefox"));
    assert_eq!(
        id("app-gnome-my\\x2dapp-12.scope").as_deref(),
        Some("my-app")
    );
    assert_eq!(id("session-3.scope"), None);
    assert_eq!(id("app-foo.scope"), None);
    assert_eq!(id("app-.service"), None);
}

#[test]
fn ps2_stale_pid_inert() {
    let s = snap(0, vec![rec(7, 100, "/", usage(1, 1))]);
    let live = ProcessRef::new(Pid::new(7), StartTime::new(100));
    let reused = ProcessRef::new(Pid::new(7), StartTime::new(101));
    assert!(s.lookup(live).is_some());
    assert_eq!(s.lookup(reused), None);
    let mut procs = MemProcs::new(s);
    assert!(procs.find(live).unwrap().is_some());
    assert_eq!(procs.find(reused), Ok(None));
}

proptest! {
    #[test]
    fn ps2_stale_pid_inert_for_any_start_time(
        pids in proptest::collection::btree_map(1u32..50, 0u64..1000, 0..20),
        probe_pid in 1u32..50,
        probe_start in 0u64..1000,
    ) {
        let records = pids.iter().map(|(p, s)| rec(*p, *s, "/", Usage::ZERO)).collect();
        let s = snap(0, records);
        let probe = ProcessRef::new(Pid::new(probe_pid), StartTime::new(probe_start));
        let expected = pids.get(&probe_pid) == Some(&probe_start);
        prop_assert_eq!(s.lookup(probe).is_some(), expected);
    }
}

const POOL: [&str; 8] = [
    "/",
    "/system.slice/a.service",
    "/u/app.slice/app-x-1.scope",
    "/u/app.slice/app-x-1.scope/c",
    "/u/app.slice/app-y-2.scope",
    "/u/libpod-g1.scope",
    "/u/libpod-g1.scope/app.slice/app-x-1.scope",
    "/u/libpod-g2.scope/deep/deeper",
];

fn arb_usage() -> impl Strategy<Value = Usage> {
    (
        0u64..1_000_000,
        0u64..1_000_000,
        0u64..1_000_000,
        0u64..1_000_000,
        0u64..1_000_000,
        0u64..1_000_000,
    )
        .prop_map(|(cpu, memory, read, written, net_rx, net_tx)| Usage {
            cpu: CpuMicros::new(cpu),
            memory: Bytes::new(memory),
            read: Bytes::new(read),
            written: Bytes::new(written),
            net_rx: Bytes::new(net_rx),
            net_tx: Bytes::new(net_tx),
        })
}

proptest! {
    /// Every process is in exactly one group, the groups' totals sum to the whole, and the
    /// group is the one with the deepest matching cgroup.
    #[test]
    fn ps1_attribution_partitions(
        procs in proptest::collection::btree_map(1u32..200, (0usize..POOL.len(), arb_usage()), 0..40),
        app_cgroups in proptest::collection::vec(0usize..POOL.len(), 0..4),
        grove_cgroups in proptest::collection::vec(0usize..POOL.len(), 0..3),
    ) {
        let records: Vec<_> = procs.iter()
            .map(|(pid, (c, u))| rec(*pid, 1, POOL[*c], *u)).collect();
        let s = snap(0, records);
        let apps: Vec<_> = app_cgroups.iter().enumerate()
            .map(|(i, c)| AppScope { app: AppKey::new(&format!("app{i}")), cgroup: cg(POOL[*c]) }).collect();
        let groves: Vec<_> = grove_cgroups.iter().enumerate()
            .map(|(i, c)| GroveCgroup { grove: GroveKey::new(&format!("grove{i}")), cgroup: cg(POOL[*c]) }).collect();
        let groups = attribute(&s, &apps, &groves).unwrap();

        // exactly one group each
        let mut seen = std::collections::BTreeSet::new();
        for g in &groups.groups {
            for m in &g.members {
                prop_assert!(seen.insert(m.process), "{:?} counted twice", m.process);
            }
        }
        prop_assert_eq!(seen.len(), s.records().len());
        // the groups sum to the whole, and each group's usage is its members'
        prop_assert_eq!(groups.total(), s.total());
        for g in &groups.groups {
            let sum = g.members.iter().try_fold(Usage::ZERO, |a, m| a.checked_add(&m.usage));
            prop_assert_eq!(sum, Some(g.usage));
        }
        // deepest match wins
        for r in s.records() {
            let depth = |p: &CgroupPath| r.cgroup.starts_with(p).then(|| p.depth());
            let best = apps.iter().map(|a| &a.cgroup).chain(groves.iter().map(|g| &g.cgroup))
                .filter_map(depth).max();
            let placed = groups.group_of(r.process).unwrap();
            match (&placed.key, best) {
                (GroupKey::System, b) => prop_assert_eq!(b, None),
                (GroupKey::App(k), Some(d)) => {
                    let a = apps.iter().find(|a| &a.app == k).unwrap();
                    prop_assert_eq!(a.cgroup.depth(), d);
                }
                (GroupKey::Grove(k), Some(d)) => {
                    let g = groves.iter().find(|g| &g.grove == k).unwrap();
                    prop_assert_eq!(g.cgroup.depth(), d);
                }
                (_, None) => prop_assert!(false, "placed with no match"),
            }
        }
    }
}

#[test]
fn rates_from_two_snapshots() {
    let a = snap(
        1_000,
        vec![rec(
            1,
            1,
            "/",
            Usage {
                cpu: CpuMicros::new(100_000),
                read: Bytes::new(1_000),
                ..Usage::ZERO
            },
        )],
    );
    let b = snap(
        3_000,
        vec![
            rec(
                1,
                1,
                "/",
                Usage {
                    cpu: CpuMicros::new(1_100_000),
                    read: Bytes::new(5_000),
                    ..Usage::ZERO
                },
            ),
            rec(2, 1, "/", usage(9, 9)),
        ],
    );
    let rates = process_rates(&a, &b).unwrap();
    assert_eq!(rates.len(), 1, "a process in only one snapshot has no rate");
    let r = rates
        .get(&ProcessRef::new(Pid::new(1), StartTime::new(1)))
        .unwrap();
    // 1 s of CPU over 2 s is half a core: 50.00 %.
    assert_eq!(r.cpu, CpuLoad::new(5_000));
    assert_eq!(r.read, BytesPerSec::new(2_000));
    assert_eq!(
        rates_between(&Usage::ZERO, &Usage::ZERO, Millis::new(0)),
        Err(ProcError::ZeroElapsed)
    );
}

#[test]
fn a_reused_pid_has_no_rate_and_an_exited_process_does_not_lower_its_group() {
    let a = snap(
        0,
        vec![
            rec(1, 1, "/g", usage(5_000_000, 0)),
            rec(2, 1, "/g", usage(1_000, 0)),
        ],
    );
    // pid 1 was replaced by a new process with a smaller counter; pid 2 kept running.
    let b = snap(
        1_000,
        vec![
            rec(1, 2, "/g", usage(10, 0)),
            rec(2, 1, "/g", usage(101_000, 0)),
        ],
    );
    let groups = attribute(
        &b,
        &[],
        &[GroveCgroup {
            grove: GroveKey::new("g"),
            cgroup: cg("/g"),
        }],
    )
    .unwrap();
    let rates = group_rates(&a, &b, &groups).unwrap();
    // pid 2: 100 ms of CPU in 1 s = 10.00 %.
    assert_eq!(
        rates
            .get(&GroupKey::Grove(GroveKey::new("g")))
            .map(|r| r.cpu),
        Some(CpuLoad::new(1_000))
    );
}

#[test]
fn counters_that_go_down_count_as_no_progress() {
    let r = rates_between(&usage(500, 0), &usage(100, 0), Millis::new(1_000)).unwrap();
    assert_eq!(r, Rates::default());
}

#[test]
fn fakes_script_snapshots_and_failures() {
    let one = snap(1, vec![]);
    let two = snap(2, vec![rec(1, 1, "/", Usage::ZERO)]);
    let mut p = MemProcs::scripted(vec![one.clone(), two.clone()]);
    assert_eq!(p.snapshot(), Ok(one));
    p.fail_next(ProcError::Unavailable);
    assert_eq!(p.snapshot(), Err(ProcError::Unavailable));
    assert_eq!(p.snapshot(), Ok(two.clone()));
    assert_eq!(p.snapshot(), Ok(two), "the last one repeats");
    assert_eq!(MemProcs::default().snapshot(), Err(ProcError::Unavailable));

    let c = CgroupSnapshot {
        at: Millis::new(0),
        cgroups: vec![CgroupRecord {
            path: cg("/g"),
            usage: usage(1, 2),
            processes: 3,
        }],
    };
    let mut cgs = MemCgroups::new(c.clone());
    assert_eq!(cgs.snapshot(), Ok(c.clone()));
    assert!(c.lookup(&cg("/g")).is_some());
    assert!(c.lookup(&cg("/h")).is_none());
    cgs.push(CgroupSnapshot {
        at: Millis::new(1),
        cgroups: vec![],
    });
    assert_eq!(cgs.snapshot().map(|s| s.at), Ok(Millis::new(1)));
}
