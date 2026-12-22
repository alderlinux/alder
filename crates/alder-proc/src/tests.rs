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
        proptest::option::of(0u64..1_000_000),
        proptest::option::of(0u64..1_000_000),
        proptest::option::of(0u64..1_000_000),
        proptest::option::of(0u64..1_000_000),
    )
        .prop_map(|(cpu, memory, read, written, net_rx, net_tx)| Usage {
            cpu: CpuMicros::new(cpu),
            memory: Bytes::new(memory),
            read: read.map(Bytes::new),
            written: written.map(Bytes::new),
            net_rx: net_rx.map(Bytes::new),
            net_tx: net_tx.map(Bytes::new),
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
                read: Some(Bytes::new(1_000)),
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
                    read: Some(Bytes::new(5_000)),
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
    assert_eq!(r.read, Some(BytesPerSec::new(2_000)));
    assert_eq!(
        r.written, None,
        "a counter absent in both readings has no rate"
    );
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

mod series_and_end {
    use super::*;
    use crate::end::*;
    use crate::series::*;
    use alder_view::{Label, Permille, SeriesSlot, Text};

    fn pr(pid: u32) -> ProcessRef {
        ProcessRef::new(Pid::new(pid), StartTime::new(1))
    }

    fn app(id: &str) -> GroupKey {
        GroupKey::App(AppKey::new(id))
    }

    #[test]
    fn a_series_is_a_ring() {
        let mut s = Series::new(Range::Minute);
        assert!(s.is_empty());
        for i in 0..70u64 {
            s.push(i);
        }
        assert_eq!(s.len(), 60);
        assert_eq!(s.values().first(), Some(&10));
        assert_eq!(s.latest(), Some(69));
        assert_eq!(s.peak(), Some(69));
        assert_eq!(Range::Minute.step(), Millis::new(1_000));
    }

    #[test]
    fn stacked_groups_stay_aligned_and_late_groups_are_backfilled() {
        let mut st = StackedSeries::new(Range::Minute);
        st.tick(&[(app("a"), 10)]);
        st.tick(&[(app("a"), 20), (app("b"), 5)]);
        st.tick(&[(app("b"), 7)]);
        assert_eq!(st.len(), 3);
        assert_eq!(st.get(&app("a")).map(Series::values), Some(vec![10, 20, 0]));
        assert_eq!(st.get(&app("b")).map(Series::values), Some(vec![0, 5, 7]));
        let stacked = st.stacked();
        assert_eq!(stacked[0], (app("a"), vec![10, 20, 0]));
        assert_eq!(stacked[1], (app("b"), vec![10, 25, 7]));
    }

    #[test]
    fn the_view_series_are_fractions_of_the_axis() {
        let mut st = StackedSeries::new(Range::Minute);
        st.tick(&[(app("a"), 250), (app("b"), 250)]);
        st.tick(&[(app("a"), 1_000), (app("b"), 1_000)]);
        let legend = |k: &GroupKey| match k {
            GroupKey::App(a) if a.as_str() == "a" => Some(Legend {
                slot: SeriesSlot::Processor,
                name: Text::new("A"),
                label: Label::new("A, processor").unwrap(),
            }),
            GroupKey::App(_) => Some(Legend {
                slot: SeriesSlot::Memory,
                name: Text::new("B"),
                label: Label::new("B, memory").unwrap(),
            }),
            GroupKey::Grove(_) | GroupKey::System => None,
        };
        let view = st.to_view(Axis::Fixed(1_000), legend).unwrap();
        assert_eq!(view.len(), 2);
        assert_eq!(
            view[0].points,
            [Permille::of(250, 1_000).unwrap(), Permille::FULL]
        );
        assert_eq!(
            view[1].points,
            [Permille::of(500, 1_000).unwrap(), Permille::FULL]
        );
        let fit = st.to_view(Axis::Fit, legend).unwrap();
        assert_eq!(fit[1].points.last(), Some(&Permille::FULL));
        assert_eq!(
            fit[1].points.first(),
            Some(&Permille::of(500, 2_000).unwrap())
        );
    }

    fn arb_event() -> impl Strategy<Value = EndEvent> {
        (0u8..3, 1u32..3, 0u64..40_000, any::<bool>(), 0u8..3).prop_map(
            |(kind, pid, now, present, permit)| {
                let process = pr(pid);
                let now = Millis::new(now);
                match kind {
                    0 => EndEvent::EndRequested { process, now },
                    1 => EndEvent::Observed { now, present },
                    _ => EndEvent::ForceQuitRequested {
                        process,
                        now,
                        permit: match permit {
                            0 => None,
                            1 => Some(ForceQuitPermit::confirmed(process)),
                            _ => Some(ForceQuitPermit::confirmed(pr(pid.saturating_add(1)))),
                        },
                    },
                }
            },
        )
    }

    proptest! {
        /// `Kill` only for a process that was sent `Terminate`, at least ten seconds earlier on
        /// the logical clock, still present at the last observation, with a permit for it.
        #[test]
        fn ps3_force_quit_is_gated(events in proptest::collection::vec(arb_event(), 0..40)) {
            let mut state = EndState::Idle;
            let mut terminated: Option<(ProcessRef, Millis)> = None;
            let mut last_present = false;
            for event in events {
                if let EndEvent::EndRequested { .. } = event { last_present = true; }
                if let EndEvent::Observed { present, .. } = event { last_present = present; }
                let (next, command) = step(state, event);
                match command {
                    Some(EndCommand::Terminate(p)) => {
                        let EndEvent::EndRequested { process, now } = event else {
                            return Err(TestCaseError::fail("Terminate without End"));
                        };
                        prop_assert_eq!(p, process);
                        terminated = Some((p, now));
                    }
                    Some(EndCommand::Kill(p)) => {
                        let EndEvent::ForceQuitRequested { process, now, permit } = event else {
                            return Err(TestCaseError::fail("Kill without Force quit"));
                        };
                        let (t, since) = terminated.expect("Terminate came first");
                        prop_assert_eq!(p, t);
                        prop_assert_eq!(p, process);
                        prop_assert!(now.get() >= since.get() + 10_000);
                        prop_assert!(last_present);
                        prop_assert_eq!(permit, Some(ForceQuitPermit::confirmed(p)));
                    }
                    None => {}
                }
                state = next;
            }
        }

        /// End and Force quit are offered exactly when the machine accepts them.
        #[test]
        fn ps3_offered_is_what_step_accepts(events in proptest::collection::vec(arb_event(), 0..30)) {
            let mut state = EndState::Idle;
            for event in events {
                for pid in 1..3 {
                    let target = pr(pid);
                    let o = offered(state, target);
                    let now = match state { EndState::Ending { now, .. } => now, _ => Millis::new(0) };
                    let end = step(state, EndEvent::EndRequested { process: target, now }).1.is_some();
                    let fq = step(state, EndEvent::ForceQuitRequested {
                        process: target, now, permit: Some(ForceQuitPermit::confirmed(target)),
                    }).1.is_some();
                    prop_assert_eq!(o, Offered { end, force_quit: fq });
                    // Force quit is never offered where End has not been sent for that process.
                    if o.force_quit {
                        let ending = matches!(state, EndState::Ending { process, .. } if process == target);
                        prop_assert!(ending);
                    }
                }
                state = step(state, event).0;
            }
        }
    }

    #[test]
    fn force_quit_appears_after_ten_seconds_and_not_before() {
        let p = pr(7);
        let (s, c) = step(
            EndState::Idle,
            EndEvent::EndRequested {
                process: p,
                now: Millis::new(1_000),
            },
        );
        assert_eq!(c, Some(EndCommand::Terminate(p)));
        assert_eq!(
            offered(s, p),
            Offered {
                end: false,
                force_quit: false
            }
        );
        let (s, _) = step(
            s,
            EndEvent::Observed {
                now: Millis::new(10_999),
                present: true,
            },
        );
        assert!(!offered(s, p).force_quit);
        let (s, _) = step(
            s,
            EndEvent::Observed {
                now: Millis::new(11_000),
                present: true,
            },
        );
        assert!(offered(s, p).force_quit);
        // Without the dialog's permit nothing is sent.
        let ask = |permit| EndEvent::ForceQuitRequested {
            process: p,
            now: Millis::new(11_000),
            permit,
        };
        assert_eq!(step(s, ask(None)), (s, None));
        // Another process's permit is no permit.
        assert_eq!(
            step(s, ask(Some(ForceQuitPermit::confirmed(pr(8))))),
            (s, None)
        );
        let (s2, c) = step(s, ask(Some(ForceQuitPermit::confirmed(p))));
        assert_eq!(c, Some(EndCommand::Kill(p)));
        // Kill is sent once.
        assert_eq!(step(s2, ask(Some(ForceQuitPermit::confirmed(p)))).1, None);
        let (s3, _) = step(
            s2,
            EndEvent::Observed {
                now: Millis::new(12_000),
                present: false,
            },
        );
        assert_eq!(s3, EndState::Finished { process: p });
        assert_eq!(
            offered(s3, p),
            Offered {
                end: true,
                force_quit: false
            }
        );
    }

    #[test]
    fn a_process_that_exits_on_its_own_never_offers_force_quit() {
        let p = pr(7);
        let (s, _) = step(
            EndState::Idle,
            EndEvent::EndRequested {
                process: p,
                now: Millis::new(0),
            },
        );
        let (s, _) = step(
            s,
            EndEvent::Observed {
                now: Millis::new(2_000),
                present: false,
            },
        );
        assert!(!offered(s, p).force_quit);
    }

    /// PS4: the machine's commands are signals to one process. This match is exhaustive, so a new
    /// command (one that stops a grove's container, say) breaks the build here and has to be
    /// argued with the claim.
    #[test]
    fn ps4_stop_grove_is_lifecycle() {
        fn signal_target(c: EndCommand) -> ProcessRef {
            match c {
                EndCommand::Terminate(p) | EndCommand::Kill(p) => p,
            }
        }
        assert_eq!(signal_target(EndCommand::Kill(pr(1))), pr(1));
    }

    /// The End machine's commands are delivered through the `Signals` port, and only to the
    /// process they name.
    #[test]
    fn end_commands_are_signals() {
        assert_eq!(
            EndCommand::Terminate(pr(1)).signal(),
            (pr(1), Signal::Terminate)
        );
        assert_eq!(EndCommand::Kill(pr(2)).signal(), (pr(2), Signal::Kill));
    }
}

#[test]
fn the_fakes_pass_the_conformance_suite() {
    let world = vec![
        rec(1, 10, "/system.slice/a.service", usage(10_000, 4096)),
        rec(2, 20, "/user.slice/b", usage(30_000, 8192)),
    ];
    let s = snap(5, world.clone());
    conformance::procs(&mut MemProcs::new(s.clone()), &world).unwrap();
    let cs = CgroupSnapshot {
        at: Millis::new(5),
        cgroups: vec![CgroupRecord {
            path: cg("/user.slice"),
            usage: usage(1, 2),
            processes: 2,
        }],
    };
    conformance::cgroups(&mut MemCgroups::new(cs.clone()), &cs).unwrap();
    let live = ProcessRef::new(Pid::new(1), StartTime::new(10));
    let reused = ProcessRef::new(Pid::new(1), StartTime::new(11));
    let mut sig = MemSignals::new(s);
    conformance::signals(&mut sig, live, reused).unwrap();
    assert_eq!(
        sig.sent(),
        [(live, Signal::Terminate)],
        "the reused pid got nothing"
    );
}

#[test]
fn an_absent_counter_is_not_zero() {
    let some = |n| Some(Bytes::new(n));
    let a = Usage {
        read: some(4),
        ..Usage::ZERO
    };
    let b = Usage {
        read: some(6),
        written: some(1),
        ..Usage::ZERO
    };
    let none = Usage::ZERO;
    // Sums: absent only when both are; a present counter is kept.
    assert_eq!(a.checked_add(&b).unwrap().read, some(10));
    assert_eq!(a.checked_add(&none).unwrap().read, some(4));
    assert_eq!(none.checked_add(&none).unwrap().read, None);
    assert_eq!(a.checked_add(&a).unwrap().written, None);
    // Rates: both readings are needed.
    let e = Millis::new(1_000);
    assert_eq!(
        rates_between(&a, &b, e).unwrap().read,
        Some(BytesPerSec::new(2))
    );
    assert_eq!(rates_between(&a, &b, e).unwrap().written, None);
    assert_eq!(rates_between(&none, &b, e).unwrap().read, None);
    assert_eq!(rates_between(&a, &none, e).unwrap().read, None);
}
