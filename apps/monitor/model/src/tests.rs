use std::num::NonZeroU32;

use alder_proc::{
    AppKey, Bytes, CgroupPath, CgroupRecord, Command as ProcessCommand, CpuMicros, GroupKey,
    GroveKey, ProcError, ProcSnapshot, StartTime, Usage,
};
use alder_view::{Chip, Dye, Lead, Permille, SeriesSlot, Tone, Trailing};
use proptest::prelude::*;

use crate::*;

proptest! {
    // The enum enforces cardinality. Independently check which one is legal
    // in counter units: over a second, a milli-core accounts for 1,000 µs.
    #[test]
    fn mn1_one_headline(
        quiet in any::<bool>(),
        sampled in any::<bool>(),
        build in any::<bool>(),
        loads in prop::collection::vec((0u32..12_001, prop::option::of(0u64..12_000_001)), 0..12),
    ) {
        let mut input = if build {
            fixtures::overview_building().unwrap()
        } else {
            fixtures::overview_quiet().unwrap()
        };
        let rust = GroveKey::new("rust");
        let template = input.groves.running[&rust].clone();
        input.quiet = quiet;
        if !sampled { input.processor.busy = None; }
        input.groves.running.retain(|key,_| build && key == &rust);
        let mut candidates = vec![];
        if build { candidates.push((rust.clone(), 6000)); }
        for (n, (limit, micros)) in loads.into_iter().enumerate() {
            let key = GroveKey::new(&format!("grove-{n}"));
            let path = CgroupPath::parse(&format!("/test/{n}")).unwrap();
            let record = CgroupRecord { path: path.clone(), usage: Usage::ZERO, processes: 0 };
            input.previous_cgroups.as_mut().unwrap().cgroups.push(record.clone());
            if let Some(cpu) = micros {
                input.cgroups.cgroups.push(CgroupRecord {
                    usage: Usage {cpu: CpuMicros::new(cpu), ..Usage::ZERO},
                    ..record
                });
                if limit != 0 && cpu >= u64::from(limit) * 1000 {
                    candidates.push((key.clone(), limit));
                }
            }
            input.groves.running.insert(key, Grove {
                cgroup: path,
                processor_limit: NonZeroU32::new(limit).map(MilliCores),
                activity: Activity::Unknown,
                ..template.clone()
            });
        }
        let one = match overview(&input).headline {
            Headline::AtLimit { grove, limit } => {
                grove != rust && candidates.contains(&(grove, limit.0.get()))
            }
            Headline::Building { grove, limit, .. } => build && grove == rust && limit.0.get() == 6000,
            Headline::Smooth { .. } => candidates.is_empty() && quiet && sampled,
            Headline::Overview => candidates.is_empty() && !(quiet && sampled),
        };
        prop_assert!(one);
    }
}

fn named(name: &str) -> OverviewView {
    let state = fixtures::named(name).unwrap();
    let (state, Command::None) = step(state, Event::Started);
    overview(&state.readings.unwrap())
}

fn rows(page: &OverviewView) -> Vec<(&str, &str, &str)> {
    page.consumers
        .as_ref()
        .unwrap()
        .using_most
        .iter()
        .map(|row| {
            let cpu = row.processor.as_ref().unwrap();
            let memory = row.memory.as_ref().unwrap();
            assert!(cpu.meter.is_some() && memory.meter.is_some());
            (row.title.as_str(), cpu.text.as_str(), memory.text.as_str())
        })
        .collect()
}

#[test]
fn overview_building_names_the_command_and_shows_who_is_busy() {
    let page = named("overview-building");
    let Headline::Building {
        grove,
        limit,
        command,
        started,
        processor_free,
        memory_free,
    } = &page.headline
    else {
        panic!("expected build")
    };
    assert_eq!(grove.as_str(), "rust");
    assert_eq!(limit.0.get(), 6000);
    assert_eq!(command.as_str(), "cargo build --release");
    assert_eq!(started.to_string(), "4 minutes ago");
    assert_eq!(processor_free.unwrap().to_string(), "42%");
    assert_eq!(memory_free.to_string(), "17.6 GB");
    assert_eq!(
        rows(&page),
        [
            ("rust", "50%", "5.1 GB"),
            ("Chrome", "5.2%", "4.2 GB"),
            ("VS Code", "2.1%", "1.6 GB"),
            ("work", "0.8%", "800 MB"),
            ("Terminal", "0.4%", "200 MB"),
            ("Files", "0.1%", "200 MB"),
        ]
    );
    let consumers = page.consumers.unwrap().using_most;
    assert!(matches!(consumers[0].lead, Lead::Grove(m, Dye::Fen) if m.letter() == 'R'));
    assert!(matches!(&consumers[0].chip,Some(Chip::Tag { text, .. }) if text.as_str()=="Grove"));
    assert_eq!(
        consumers[0].detail,
        Detail::Grove {
            command: Some(ProcessCommand::new("cargo build")),
            busiest: vec![
                ProcessSummary {
                    command: ProcessCommand::new("rustc"),
                    count: 8
                },
                ProcessSummary {
                    command: ProcessCommand::new("rust-analyzer"),
                    count: 1
                }
            ],
            idle: false,
            processes: None,
        }
    );
    assert_eq!(
        consumers[1].detail,
        Detail::App {
            tabs: Some(14),
            windows: None,
            processes: Some(23)
        }
    );
    assert_eq!(
        consumers[2].detail,
        Detail::App {
            tabs: None,
            windows: Some(2),
            processes: Some(11)
        }
    );
    assert_eq!(
        consumers[3].detail,
        Detail::Grove {
            command: None,
            busiest: vec![ProcessSummary {
                command: ProcessCommand::new("hugo server"),
                count: 1
            }],
            idle: false,
            processes: Some(4)
        }
    );
    assert_eq!(
        consumers[4].detail,
        Detail::App {
            tabs: None,
            windows: Some(3),
            processes: None
        }
    );
    assert_eq!(
        consumers[5].detail,
        Detail::App {
            tabs: None,
            windows: Some(2),
            processes: None
        }
    );
    assert_eq!(
        consumers[1]
            .memory
            .as_ref()
            .unwrap()
            .meter
            .as_ref()
            .unwrap()
            .value
            .get(),
        525
    );
    let [rust, work, docs] = page.groves.as_slice() else {
        panic!("expected two running groves and one stopped")
    };
    assert_eq!(docs.key.as_str(), "docs");
    assert!(matches!(&rust.status,Chip::Pill{tone:Tone::Ok,text} if text.as_str()=="Running"));
    assert!(
        matches!(&work.chip,Chip::Grove {monogram,dye:Dye::Ochre,name} if name.as_str()=="work" && monogram.letter()=='W')
    );
    let cpu = rust.processor.as_ref().unwrap();
    assert_eq!(cpu.used.get(), 60_000);
    assert_eq!(cpu.limit, Some(*limit));
    assert_eq!(cpu.meter.as_ref().unwrap().value, Permille::FULL);
    assert!(
        matches!(&rust.memory,Some(MemoryUse::Limited {figure,meter:Some(m)}) if figure.to_string()=="5.1 of 8 GB" && m.value.get()==637)
    );
    assert_eq!(work.processor.as_ref().unwrap().limit, None);
    assert!(
        matches!(&work.memory,Some(MemoryUse::Unlimited {figure,meter:Some(m)}) if figure.to_string()=="800 MB" && m.value.get()==25)
    );
}

#[test]
fn overview_quiet_orders_terminal_before_rust_then_breaks_ties_by_identity() {
    // 14b puts rust (0.1%) before Terminal (0.3%). Keep its measurements,
    // but sort on the actual processor use as #351 requires.
    let page = named("overview-quiet");
    let Headline::Smooth {
        most_memory: Some(app),
        idle_grove: Some(idle),
    } = &page.headline
    else {
        panic!("expected smooth")
    };
    assert_eq!(app.name.as_str(), "Chrome");
    assert_eq!(app.used.to_string(), "4.2 GB");
    assert_eq!(app.tabs, Some(14));
    assert_eq!(idle.as_str(), "rust");
    assert_eq!(
        rows(&page),
        [
            ("Chrome", "3.1%", "4.2 GB"),
            ("VS Code", "1.2%", "1.6 GB"),
            ("Terminal", "0.3%", "200 MB"),
            ("rust", "0.1%", "1 GB"),
            ("work", "0.1%", "200 MB"),
            ("Files", "0.1%", "200 MB"),
        ]
    );
    assert_eq!(
        page.consumers.unwrap().using_most[3].detail,
        Detail::Grove {
            command: None,
            busiest: vec![ProcessSummary {
                command: ProcessCommand::new("rust-analyzer"),
                count: 1
            }],
            idle: true,
            processes: None
        }
    );
    for row in &page.groves {
        // 0.1% of 12 cores is 12 thousandths, not 0.1 cores as drawn.
        assert_eq!(row.processor.as_ref().unwrap().used.get(), 120);
    }
    assert!(
        matches!(&page.groves[0].memory,Some(MemoryUse::Limited {figure,..}) if figure.to_string()=="1 of 8 GB")
    );
}

#[test]
fn both_sidebars_share_the_cards_quantities_and_the_selected_page() {
    for (name, figures) in [
        (
            "overview-building",
            ["58%", "14.4 GB", "12%", "38 MB/s", "2.4 MB/s", "31 W"],
        ),
        (
            "overview-quiet",
            ["7%", "9.5 GB", "4%", "200 KB/s", "300 KB/s", "9 W"],
        ),
    ] {
        let page = named(name);
        let sidebar = page.sidebar.unwrap();
        assert_eq!(sidebar.selected().unwrap().as_str(), "overview");
        let sections = sidebar.sections();
        assert_eq!(
            sections[1].heading.as_ref().unwrap().as_str(),
            "Performance"
        );
        let labels: Vec<_> = sections
            .iter()
            .flat_map(|s| &s.rows)
            .map(|r| r.title.as_str())
            .collect();
        assert_eq!(
            labels,
            [
                "Overview",
                "Apps & groves",
                "Processor",
                "Memory",
                "Graphics",
                "Storage",
                "Network",
                "Power",
                "Startup apps"
            ]
        );
        assert_eq!(sections[0].rows[1].trailing, Trailing::Count(10));
        assert_eq!(sections[2].rows[0].trailing, Trailing::Count(6));
        for (row, expected) in sections[1].rows.iter().zip(figures) {
            assert_eq!(row.trailing, Trailing::Text(Text::new(expected)));
            assert!(row.label.as_str().contains(expected));
        }
        assert_eq!(page.processor.busy.unwrap().to_string(), figures[0]);
        assert_eq!(page.memory.in_use.unwrap().to_string(), figures[1]);
        assert_eq!(page.graphics.unwrap().busy.to_string(), figures[2]);
        assert_eq!(page.network.unwrap().down.unwrap().to_string(), figures[4]);
        assert_eq!(page.footer.release.unwrap().as_str(), "Alder 26.12.1");
        assert_eq!(page.footer.processor.unwrap().as_str(), "Ryzen");
        assert_eq!(page.footer.cores.get(), 12);
        assert_eq!(page.footer.memory.to_string(), "32 GB");
        assert_eq!(page.footer.uptime.unwrap().to_string(), "2 days");
        assert_eq!(
            page.ranges.map(|r| r.to_string()),
            ["1 min", "1 hour", "1 day"]
        );
    }
}

proptest! {
    #[test]
    fn memory_segments_account_for_the_whole_used_share(
        parts in prop::array::uniform3(0u64..1_000_000_000_000),
        free in 1u64..1_000_000_000_000,
    ) {
        let used = parts.iter().sum::<u64>();
        let total = used + free;
        let segments = crate::overview::memory_segments(parts.map(Bytes::new), Bytes::new(total)).unwrap();
        let sum = segments.iter().map(|s| s.share.get()).sum::<u16>();
        prop_assert_eq!(sum, Permille::of(used, total).unwrap().get());
        for (segment, bytes) in segments.iter().zip(parts) {
            let floor = Permille::of(bytes, total).unwrap().get();
            prop_assert!((floor..=floor + 1).contains(&segment.share.get()));
            prop_assert_eq!(segment.tint, alder_view::Tint::Series(SeriesSlot::Memory));
        }
    }
}

#[test]
fn cards_match_the_mockup_traces_legends_and_laptop() {
    for (name, cpu_temp, speed, gpu_temp, apps, groves, free, up, power, left, fans) in [
        (
            "overview-building",
            71_000,
            4100,
            64_000,
            "7.1 GB",
            "5.9 GB",
            "17.6 GB",
            "180 KB/s",
            31_000,
            "1 h 50 min",
            2900,
        ),
        (
            "overview-quiet",
            48_000,
            1600,
            45_000,
            "6.9 GB",
            "1.2 GB",
            "22.5 GB",
            "24 KB/s",
            9000,
            "6 h 10 min",
            0,
        ),
    ] {
        let page = named(name);
        assert_eq!(page.processor.temperature.unwrap().get(), cpu_temp);
        assert_eq!(page.processor.speed.unwrap().get(), speed);
        assert_eq!(page.processor.cores.get(), 12);
        assert_eq!(page.memory.free.to_string(), free);
        assert_eq!(page.memory.cache.to_string(), "9.6 GB");
        let breakdown = page.memory.breakdown.unwrap();
        assert_eq!(breakdown.apps.to_string(), apps);
        assert_eq!(breakdown.groves.to_string(), groves);
        assert_eq!(breakdown.system.to_string(), "1.4 GB");
        assert_eq!(breakdown.meter.segments.len(), 3);
        let used = breakdown
            .meter
            .segments
            .iter()
            .map(|s| s.share.get())
            .sum::<u16>();
        let sample = fixtures::named(name).unwrap().readings.unwrap().memory;
        let capacity = sample.total.get();
        assert_eq!(
            used,
            Permille::of(capacity - sample.available.get(), capacity)
                .unwrap()
                .get()
        );
        let graphics = page.graphics.unwrap();
        assert_eq!(graphics.name.as_str(), "Radeon 890M");
        assert_eq!(graphics.temperature.unwrap().get(), gpu_temp);
        assert!(
            matches!(graphics.memory, Some(VideoMemory::UsedOf(figure)) if figure.to_string() == "1.1 of 8 GB")
        );
        let network = page.network.unwrap();
        assert_eq!(network.connection.unwrap().as_str(), "Wi-Fi");
        assert_eq!(network.name.unwrap().as_str(), "Fen 5 GHz");
        assert_eq!(network.up.unwrap().to_string(), up);
        let traffic = network.chart.unwrap();
        assert!(traffic.lines[1].dashed);
        assert_eq!(traffic.lines[1].series.points[0].get(), 77);
        for (slot, chart) in [
            (SeriesSlot::Processor, page.processor.chart.unwrap()),
            (SeriesSlot::Graphics, graphics.chart.unwrap()),
            (SeriesSlot::Network, traffic),
        ] {
            assert!(!chart.lines[0].dashed);
            for line in chart.lines {
                assert_eq!(line.series.slot, slot);
                assert_eq!(line.series.points.len(), 61);
                assert_ne!(line.series.points.first(), line.series.points.last());
            }
        }
        assert_eq!(page.laptop.storage.unwrap().to_string(), "300 of 512 GB");
        assert_eq!(page.laptop.temperature, page.processor.temperature);
        let battery = page.laptop.battery.unwrap();
        assert_eq!(battery.level.to_string(), "82%");
        assert_eq!(battery.draw.unwrap().power.get(), power);
        assert_eq!(battery.left.unwrap().to_string(), left);
        assert_eq!(fixtures::reference_fan_rpm(name), Some(fans));
    }
}

#[test]
fn attribution_partitions_processes_even_below_the_cut_and_with_different_cgroup_usage() {
    for mut r in [
        fixtures::overview_building().unwrap(),
        fixtures::overview_quiet().unwrap(),
    ] {
        // A scope above the groves must not capture their children. Change the
        // kernel account independently: it, not RSS, backs the limit figure.
        r.apps
            .get_mut(&AppKey::new("files"))
            .unwrap()
            .scopes
            .insert(CgroupPath::parse("/user.slice").unwrap());
        let rust = &r.groves.running[&GroveKey::new("rust")];
        r.cgroups
            .cgroups
            .iter_mut()
            .find(|c| c.path == rust.cgroup)
            .unwrap()
            .usage
            .memory = Bytes::new(7_000_000_000);
        let page = overview(&r);
        assert!(
            matches!(&page.groves[0].memory,Some(MemoryUse::Limited{figure,..}) if figure.to_string()=="7 of 8 GB")
        );
        assert!(page.memory.breakdown.is_none());
        let consumers = page.consumers.unwrap();
        let rust = consumers
            .using_most
            .iter()
            .find(|row| row.key == GroupKey::Grove(GroveKey::new("rust")))
            .unwrap();
        assert_eq!(rust.memory.as_ref().unwrap().text.as_str(), "7 GB");
        assert_ne!(rust.process_total.memory, Bytes::new(7_000_000_000));
        assert_ne!(rust.process_total, Usage::ZERO);
        let total = consumers
            .using_most
            .iter()
            .try_fold(consumers.other_processes.unwrap(), |sum, row| {
                sum.checked_add(&row.process_total)
            });
        assert_eq!(total, r.processes.total());
    }
}

#[test]
fn limit_priority_uses_raw_cgroup_rates_then_stable_identity_not_evidence_order() {
    let mut r = fixtures::overview_building().unwrap();
    r.quiet = true;
    let work = r.groves.running.get_mut(&GroveKey::new("work")).unwrap();
    work.processor_limit = NonZeroU32::new(1500).map(MilliCores);
    let work_path = work.cgroup.clone();
    let set_work = |r: &mut Readings, micros| {
        r.cgroups
            .cgroups
            .iter_mut()
            .find(|c| c.path == work_path)
            .unwrap()
            .usage
            .cpu = CpuMicros::new(micros)
    };
    set_work(&mut r, 6_000_000);
    let page = overview(&r);
    assert!(matches!(&page.headline,Headline::Building {grove,..} if grove.as_str()=="rust"));
    r.cgroups.cgroups.reverse();
    assert_eq!(overview(&r), page);
    set_work(&mut r, 6_000_100);
    assert!(
        matches!(overview(&r).headline,Headline::AtLimit {grove,limit} if grove.as_str()=="work" && limit.0.get()==1500)
    );
    set_work(&mut r, 1_499_999);
    r.groves
        .running
        .get_mut(&GroveKey::new("rust"))
        .unwrap()
        .processor_limit = None;
    assert_eq!(overview(&r).headline, Headline::Overview);
    set_work(&mut r, 1_500_000);
    assert!(matches!(overview(&r).headline, Headline::AtLimit { .. }));
}

#[test]
fn saturation_is_not_build_evidence_and_reused_pids_do_not_name_a_build() {
    let mut r = fixtures::overview_building().unwrap();
    let key = GroveKey::new("rust");
    for activity in [Activity::Idle, Activity::Unknown] {
        r.groves.running.get_mut(&key).unwrap().activity = activity;
        let page = overview(&r);
        assert!(matches!(page.headline, Headline::AtLimit { .. }));
        assert!(matches!(
            page.consumers.unwrap().using_most[0].detail,
            Detail::Grove { idle: false, .. }
        ));
    }
    let mut r = fixtures::overview_building().unwrap();
    let Activity::Build { process, .. } = &mut r.groves.running.get_mut(&key).unwrap().activity
    else {
        panic!()
    };
    process.start = StartTime::new(99);
    assert!(matches!(overview(&r).headline, Headline::AtLimit { .. }));
    r.previous_cgroups = None;
    assert_eq!(overview(&r).headline, Headline::Overview);
}

#[test]
fn a_missing_or_reset_counter_is_not_a_measured_zero() {
    let mut r = fixtures::overview_quiet().unwrap();
    let path = r.groves.running[&GroveKey::new("rust")].cgroup.clone();
    r.cgroups
        .cgroups
        .iter_mut()
        .find(|c| c.path == path)
        .unwrap()
        .usage
        .cpu = CpuMicros::new(0);
    assert_eq!(
        overview(&r).groves[0]
            .processor
            .as_ref()
            .unwrap()
            .used
            .get(),
        0
    );
    r.previous_cgroups
        .as_mut()
        .unwrap()
        .cgroups
        .iter_mut()
        .find(|c| c.path == path)
        .unwrap()
        .usage
        .cpu = CpuMicros::new(1);
    assert_eq!(overview(&r).groves[0].processor, None);
    r.cgroups.cgroups.retain(|c| c.path != path);
    let page = overview(&r);
    assert_eq!(page.groves[0].memory, None);
    assert!(matches!(
        page.headline,
        Headline::Smooth {
            most_memory: None,
            ..
        }
    ));
    r.previous_cgroups = Some(r.cgroups.clone());
    assert!(
        overview(&r)
            .consumers
            .unwrap()
            .using_most
            .iter()
            .all(|row| row.processor.is_none())
    );
}

#[test]
fn absent_sources_drop_their_figures_and_pages_not_the_rest_of_the_overview() {
    let mut r = fixtures::overview_quiet().unwrap();
    r.graphics = None;
    r.processor.temperature = None;
    r.processor.speed = None;
    r.processor.uptime = None;
    r.processor.busy = None;
    r.battery = None;
    r.draw = None;
    r.network = None;
    r.storage = None;
    let page = overview(&r);
    assert_eq!(page.headline, Headline::Overview);
    assert_eq!(
        page.laptop,
        Laptop {
            temperature: None,
            storage: None,
            battery: None
        }
    );
    assert!(page.graphics.is_none() && page.network.is_none());
    assert!(page.processor.chart.is_none() && page.processor.speed.is_none());
    assert!(page.footer.uptime.is_none());
    let sidebar = page.sidebar.unwrap();
    let perf = &sidebar.sections()[1].rows;
    assert_eq!(perf.len(), 2);
    assert_eq!(perf[0].trailing, Trailing::None);
    assert_eq!(perf[1].trailing, Trailing::Text(Text::new("9.5 GB")));
}

#[test]
fn an_attribution_overflow_does_not_fabricate_rows_or_lose_a_limit() {
    let mut r = fixtures::overview_building().unwrap();
    let mut records = r.processes.records().to_vec();
    records[0].usage.memory = Bytes::new(u64::MAX);
    r.processes = ProcSnapshot::new(r.processes.at(), records).unwrap();
    let page = overview(&r);
    assert_eq!(page.consumers, Err(ProcError::Overflow));
    assert!(matches!(page.headline,Headline::AtLimit {grove,..} if grove.as_str()=="rust"));
    assert!(page.memory.breakdown.is_none());
}

#[test]
fn six_visible_rows_alone_sum_to_a_snapshot_with_no_other_processes() {
    let mut r = fixtures::overview_building().unwrap();
    r.apps
        .retain(|key, _| !key.as_str().starts_with("background"));
    let mut records: Vec<_> = r
        .processes
        .records()
        .iter()
        .filter(|p| !p.command.as_str().starts_with("background") && p.command.as_str() != "system")
        .cloned()
        .collect();
    for record in &mut records {
        // Members below the grove root still belong to it, not the system.
        if record.command.as_str() == "rustc" {
            let root = &r.groves.running[&GroveKey::new("rust")].cgroup;
            record.cgroup = CgroupPath::parse(&format!("{root}/container")).unwrap();
        }
        record.usage.read = Some(Bytes::new(42));
    }
    r.processes = ProcSnapshot::new(r.processes.at(), records).unwrap();
    let consumers = overview(&r).consumers.unwrap();
    assert_eq!(consumers.using_most.len(), 6);
    assert_eq!(consumers.other_processes, Some(Usage::ZERO));
    let total = consumers
        .using_most
        .iter()
        .try_fold(Usage::ZERO, |sum, row| sum.checked_add(&row.process_total));
    assert_eq!(total, r.processes.total());
}

fn add_files_scope(r: &mut Readings, path: &str, micros: u64, bytes: u64) {
    let path = CgroupPath::parse(path).unwrap();
    r.apps
        .get_mut(&AppKey::new("files"))
        .unwrap()
        .scopes
        .insert(path.clone());
    let record = CgroupRecord {
        path,
        usage: Usage::ZERO,
        processes: 1,
    };
    r.previous_cgroups
        .as_mut()
        .unwrap()
        .cgroups
        .push(record.clone());
    r.cgroups.cgroups.push(CgroupRecord {
        usage: Usage {
            cpu: CpuMicros::new(micros),
            memory: Bytes::new(bytes),
            ..Usage::ZERO
        },
        ..record
    });
}

#[test]
fn app_scopes_equal_to_or_inside_a_grove_never_charge_the_app() {
    let mut r = fixtures::overview_building().unwrap();
    let expected = overview(&r);
    let root = r.groves.running[&GroveKey::new("rust")].cgroup.clone();
    let files = r.apps.get_mut(&AppKey::new("files")).unwrap();
    files.scopes.insert(root.clone());
    assert_eq!(overview(&r), expected);

    // An app scope below the grove must not take its initiating process
    // away from the grove, or duplicate the child's charge in Files.
    let nested = &format!("{root}/container/app");
    let mut records = r.processes.records().to_vec();
    let build = records
        .iter_mut()
        .find(|p| p.command.as_str() == "cargo build")
        .unwrap();
    build.cgroup = CgroupPath::parse(nested).unwrap();
    add_files_scope(
        &mut r,
        nested,
        build.usage.cpu.get(),
        build.usage.memory.get(),
    );
    r.processes = ProcSnapshot::new(r.processes.at(), records).unwrap();
    assert_eq!(overview(&r), expected);
}

#[test]
fn an_inclusive_parent_with_another_owner_inside_has_no_unambiguous_total() {
    for parent in ["/user.slice", "/apps"] {
        let mut r = fixtures::overview_building().unwrap();
        // Keep Files inside the six-row cut even when its rate is absent.
        r.apps
            .retain(|key, _| !key.as_str().starts_with("background"));
        let records = r
            .processes
            .records()
            .iter()
            .filter(|p| !p.command.as_str().starts_with("background"))
            .cloned()
            .collect();
        r.processes = ProcSnapshot::new(r.processes.at(), records).unwrap();
        add_files_scope(&mut r, parent, 7_000_000, 9_000_000_000);
        let page = overview(&r);
        let rows = &page.consumers.unwrap().using_most;
        let files = rows
            .iter()
            .find(|row| row.title.as_str() == "Files")
            .unwrap();
        assert_eq!(files.processor, None);
        assert_eq!(files.memory, None);
        assert_eq!(files.process_total.memory.get(), 200_000_000);
        assert_eq!(rows[0].title.as_str(), "rust");
        assert_eq!(rows[0].processor.as_ref().unwrap().text.as_str(), "50%");
        assert_eq!(rows[0].memory.as_ref().unwrap().text.as_str(), "5.1 GB");
        assert_eq!(rows[1].title.as_str(), "Chrome");
        assert_eq!(rows[1].processor.as_ref().unwrap().text.as_str(), "5.2%");
        assert!(page.memory.breakdown.is_none());
    }
}

#[test]
fn nested_scopes_of_one_app_are_charged_once_and_disjoint_scopes_still_add() {
    let mut r = fixtures::overview_building().unwrap();
    let expected = overview(&r);
    add_files_scope(&mut r, "/apps/files/helper", 10_000, 100_000_000);
    assert_eq!(overview(&r), expected);
    add_files_scope(&mut r, "/apps/files-extra", 12_000, 100_000_000);
    assert_eq!(
        rows(&overview(&r)).last(),
        Some(&("Files", "0.2%", "300 MB"))
    );
}

#[test]
fn graphics_keeps_used_memory_without_an_invented_capacity() {
    let mut r = fixtures::overview_quiet().unwrap();
    r.graphics.as_mut().unwrap().memory_total = None;
    let memory = |r: &Readings| overview(r).graphics.unwrap().memory;
    assert!(matches!(memory(&r), Some(VideoMemory::Used(used)) if used.to_string() == "1.1 GB"));
    r.graphics.as_mut().unwrap().memory_used = Some(Bytes::new(0));
    assert!(matches!(memory(&r), Some(VideoMemory::Used(used)) if used.to_string() == "0 B"));
    r.graphics.as_mut().unwrap().memory_used = None;
    assert_eq!(memory(&r), None);
    r.graphics.as_mut().unwrap().memory_total = Some(Bytes::new(8_000_000_000));
    assert_eq!(memory(&r), None);
}

#[test]
fn upload_only_history_is_a_primary_line_and_missing_rates_do_not_plot_zeroes() {
    let mut r = fixtures::overview_building().unwrap();
    let network = r.network.as_mut().unwrap();
    network.down = None;
    let points = network.up_history.clone();
    let card = overview(&r).network.unwrap();
    assert_eq!(card.down, None);
    assert_eq!(card.up.unwrap().to_string(), "180 KB/s");
    let chart = card.chart.unwrap();
    assert_eq!(chart.lines.len(), 1);
    assert_eq!(chart.label.as_str(), "Up: 180 KB/s");
    assert_eq!(chart.lines[0].series.points, points);
    assert!(!chart.lines[0].dashed);
    r.network.as_mut().unwrap().up = None;
    assert!(overview(&r).network.unwrap().chart.is_none());
    r.network.as_mut().unwrap().down = Some(alder_proc::BytesPerSec::new(0));
    let chart = overview(&r).network.unwrap().chart.unwrap();
    assert_eq!(chart.lines.len(), 1);
    assert_eq!(chart.label.as_str(), "Down: 0 B/s");
}

#[test]
fn comparative_meters_announce_the_reading_not_the_fraction_of_the_scale() {
    let page = named("overview-building");
    let consumers = page.consumers.unwrap();
    let rust = &consumers.using_most[0];
    let cpu = rust.processor.as_ref().unwrap().meter.as_ref().unwrap();
    assert_eq!(cpu.value, Permille::FULL);
    assert_eq!(cpu.label.as_str(), "processor: 50%");
    let memory = rust.memory.as_ref().unwrap().meter.as_ref().unwrap();
    assert_eq!(memory.value.get(), 637);
    assert_eq!(memory.label.as_str(), "memory: 5.1 GB");
    let quota = page.groves[0]
        .processor
        .as_ref()
        .unwrap()
        .meter
        .as_ref()
        .unwrap();
    assert_eq!(quota.label.as_str(), "processor: 100% of limit");
}
