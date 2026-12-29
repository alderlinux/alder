//! 14c is a different observation from 14: keep its counters independent.
use super::*;
use crate::ProcessGroup;
use crate::apps::StopTarget;
use crate::ending::{self, Ending, Event, Outcome, RowKey, Target};
use alder_proc::machine::{ProcessDetail, Uid};
use alder_proc::{Delivery, Millis};
use groves_core::{fake::FakeGroves, kernel::GroveName};

fn transfers(usage: &mut Usage, disk: Option<u64>, network: Option<u64>) {
    usage.read = disk.map(Bytes::new);
    usage.written = disk.map(|_| Bytes::default());
    usage.net_rx = network.map(Bytes::new);
    usage.net_tx = network.map(|_| Bytes::default());
}

fn earlier(mut u: Usage) -> Usage {
    u.cpu = CpuMicros::default();
    u.read = u.read.map(|_| Bytes::default());
    u.net_rx = u.net_rx.map(|_| Bytes::default());
    u
}

/// Apps & groves with the sixteen processes of rust and the other running groups.
pub fn apps_rust_open() -> Option<Readings> {
    tree(false)
}

pub(super) fn tree(processor: bool) -> Option<Readings> {
    let mut r = overview_building()?;
    r.groves = Directory::from_port(&port::service(true, true)?);
    let mut records = Records::default();
    r.apps = records.apps(true)?;
    records.cgroups.clear();
    // Four background apps are counted by the drawing but left below the fold.
    for (key, n) in [
        ("background-1", 15),
        ("background-2", 15),
        ("background-3", 14),
        ("background-4", 14),
    ] {
        records.add(
            &CgroupPath::parse(&format!("/apps/{key}")).ok()?,
            key,
            n,
            0,
            0,
        )?;
    }
    let rust = r.groves.running.get_mut(&GroveKey::new("rust"))?;
    let path = &rust.cgroup.clone();
    let process = records.add(path, "cargo build --release", 1, 48_000, 96_000_000)?;
    rust.activity = Activity::Build {
        process,
        command: Command::new("cargo build --release"),
        started: Timestamp::from_millis(1_799_999_760_000),
    };
    records.add(path, "rustc", 8, 5_664_000, 3_400_000_000)?;
    records.add(path, "rust-analyzer", 1, 252_000, 1_200_000_000)?;
    records.add(path, "sccache", 1, 36_000, 210_000_000)?;
    records.add(path, "bash", 2, 0, 18_000_000)?;
    records.add(path, "cargo-watch", 2, 0, 20_000_000)?;
    records.add(path, "init", 1, 0, 1_000_000)?;
    let work = &r.groves.running.get(&GroveKey::new("work"))?.cgroup;
    records.add(work, "hugo server", 1, 96_000, 770_000_000)?;
    records.add(work, "bash", 3, 0, 30_000_000)?;
    records.add(&CgroupPath::root(), "system", 96, 168_000, 1_900_000_000)?;
    let mut system = (300_000, 4_000);
    let mut chrome = (200_000, 1_800_000);
    let mut code = 100_000;
    for p in &mut records.processes {
        if &p.cgroup == path {
            let (glyph, note) = match p.command.as_str() {
                "rustc" => ("hammer", "Compiling gtk4, zbus and 6 more crates"),
                "rust-analyzer" => ("code", "Indexing ~/Projects/alder · for VS Code"),
                "cargo build --release" => ("package", "Started 08:10 in a Terminal tab"),
                "sccache" => ("layers", "Compiler cache server"),
                "bash" => ("square-terminal", "Shells in two Terminal tabs"),
                "cargo-watch" => ("square-terminal", "Watching for changes"),
                _ => ("settings", "Grove init process"),
            };
            r.tasks
                .insert(p.process, (IconName::new(glyph).ok()?, Text::new(note)));
        }
        let u = &mut p.usage;
        // 14d is a different tick from 14c: rust 6 cores, apps 0.72
        // (Chrome 0.624, VS Code 0.048, Terminal 0.048), System 0.24.
        if processor {
            match p.command.as_str() {
                "hugo server" => u.cpu = CpuMicros::default(),
                "vscode" => u.cpu = CpuMicros::new(4_364),
                "system" => u.cpu = CpuMicros::new(2_500),
                _ => (),
            }
        }
        match p.command.as_str() {
            "rustc" => transfers(u, Some(4_500_000), None),
            "rust-analyzer" => transfers(u, Some(1_100_000), None),
            "sccache" => transfers(u, Some(600_000), None),
            "cargo build --release" => transfers(u, None, Some(400_000)),
            "hugo server" => transfers(u, None, Some(12_000)),
            "chrome" => {
                let (disk, network) = std::mem::take(&mut chrome);
                transfers(u, Some(disk), Some(network));
            }
            "vscode" => transfers(u, Some(std::mem::take(&mut code)), None),
            "system" => {
                let (disk, network) = std::mem::take(&mut system);
                transfers(u, Some(disk), Some(network));
            }
            "terminal" => u.memory = Bytes::new(210_000_000),
            "files" => {
                u.memory = Bytes::new(180_000_000);
                u.cpu = CpuMicros::default();
            }
            _ => (),
        }
    }
    for app in r.apps.values() {
        for scope in &app.scopes {
            records.record(scope)?;
        }
    }
    for grove in r.groves.running.values() {
        records.record(&grove.cgroup)?;
    }
    let rust = &r.groves.running.get(&GroveKey::new("rust"))?.cgroup;
    let counters = &mut records.cgroups.iter_mut().find(|c| &c.path == rust)?.usage;
    counters.memory = Bytes::new(5_100_000_000);
    counters.read = Some(Bytes::new(38_000_000));
    let mut prev = records.processes.clone();
    for p in &mut prev {
        p.usage = earlier(p.usage);
    }
    r.previous_processes = Some(ProcSnapshot::new(alder_proc::Millis::new(1000), prev).ok()?);
    r.processes = ProcSnapshot::new(alder_proc::Millis::new(2000), records.processes).ok()?;
    r.cgroups.cgroups = records.cgroups;
    let mut prev = r.cgroups.clone();
    prev.at = alder_proc::Millis::new(1000);
    for c in &mut prev.cgroups {
        c.usage = earlier(c.usage);
    }
    r.previous_cgroups = Some(prev);
    Some(r)
}

/// `14q`: Apps & groves with Groves unavailable — unambiguously identified container
/// processes appear under "Other" with "Not named", no stale grove names or limits,
/// and normal host apps remain visible.
pub fn apps_groves_down() -> Option<Readings> {
    let mut r = apps_rust_open()?;
    let old_rust = r.groves.running.get(&GroveKey::new("rust"))?.cgroup.clone();
    let old_work = r.groves.running.get(&GroveKey::new("work"))?.cgroup.clone();
    let new_rust = CgroupPath::parse(
        "/user.slice/user-1000.slice/user@1000.service/user.slice/\
         libpod-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.scope",
    )
    .ok()?;
    let new_work = CgroupPath::parse(
        "/user.slice/user-1000.slice/user@1000.service/user.slice/\
         libpod-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.scope",
    )
    .ok()?;
    let remap = |path: &CgroupPath| {
        if path == &old_rust {
            new_rust.clone()
        } else if path == &old_work {
            new_work.clone()
        } else {
            path.clone()
        }
    };
    let remap_procs = |snap: &ProcSnapshot| {
        let records = snap
            .records()
            .iter()
            .map(|p| ProcRecord {
                cgroup: remap(&p.cgroup),
                ..p.clone()
            })
            .collect();
        ProcSnapshot::new(snap.at(), records).ok()
    };
    let remap_cgroups = |snap: &CgroupSnapshot, zero_work_disk: bool| {
        let cgroups = snap
            .cgroups
            .iter()
            .map(|c| {
                let mut usage = c.usage;
                if zero_work_disk && c.path == old_work {
                    usage.read = Some(Bytes::default());
                    usage.written = Some(Bytes::default());
                }
                CgroupRecord {
                    path: remap(&c.path),
                    usage,
                    processes: c.processes,
                }
            })
            .collect();
        CgroupSnapshot {
            at: snap.at,
            cgroups,
        }
    };
    r.processes = remap_procs(&r.processes)?;
    if let Some(prev) = &r.previous_processes {
        r.previous_processes = Some(remap_procs(prev)?);
    }
    r.cgroups = remap_cgroups(&r.cgroups, true);
    if let Some(prev) = &r.previous_cgroups {
        r.previous_cgroups = Some(remap_cgroups(prev, true));
    }
    // Never carry stale grove names or task notes from a prior directory.
    r.tasks.clear();
    r.groves = Directory::from_port(&FakeGroves::unavailable());
    r.processor.minute = Default::default();
    Some(r)
}

/// `14e`: the tree of `14c`, Chrome asked to close ten seconds ago and still
/// running. Every process is the viewer's own.
pub(super) fn end_waiting() -> Option<(Readings, Ending)> {
    let mut r = apps_rust_open()?;
    let me = Uid::new(1000);
    r.viewer = Some(me);
    r.details = r
        .processes
        .records()
        .iter()
        .map(|p| {
            let detail = ProcessDetail {
                owner: me,
                threads: 1,
            };
            (p.process, detail)
        })
        .collect();
    let key = ProcessGroup::App(AppKey::new("chrome"));
    let app = r.apps.get(&AppKey::new("chrome"))?;
    let processes = r
        .processes
        .records()
        .iter()
        .filter(|p| app.scopes.iter().any(|s| p.cgroup.starts_with(s)))
        .map(|p| (p.process, Some(me)))
        .collect();
    let row = RowKey {
        group: key,
        command: None,
        process: None,
    };
    let target = Target {
        row: row.clone(),
        title: app.name.as_str().to_owned(),
        processes,
        viewer: Some(me),
    };
    let mut ending = Ending::default();
    ending.step(Event::End(target));
    // No window is left to close; the processes are asked by signal.
    let mut sends = ending.step(Event::Asked {
        job: ending.job_of(&row)?,
        windows: Some(0),
        now: Millis::new(0),
    });
    while let Some(command) = sends.pop() {
        if let ending::Command::Send {
            job,
            process,
            signal,
            ..
        } = command
        {
            ending.step(Event::Delivered {
                job,
                process,
                signal,
                outcome: Outcome::Delivered(Delivery::Sent),
                now: Millis::new(0),
            });
        }
    }
    ending.step(Event::Observed {
        now: Millis::new(10_000),
        alive: r.processes.records().iter().map(|p| p.process).collect(),
    });
    Some((r, ending))
}

/// Simulate the next sample after an identity-bound stop request (#1402). Never contact
/// the session service for a fixture, even if the user has a real grove of the same name.
pub fn after_stop_target(r: &mut Readings, target: &StopTarget) -> Option<()> {
    let has = |name: &str| r.groves.inactive.iter().any(|g| g.key.as_str() == name);
    let service: FakeGroves = port::service(has("docs"), has("sandbox"))?;
    let path = r.groves.running.get(&target.key)?.cgroup.clone();
    for row in &r.groves.inactive {
        service.set_state(
            &GroveName::parse(row.key.as_str()).ok()?,
            groves_core::port::GroveState::Stopped,
            None,
        );
    }
    crate::apps::stop_bound(&service, &r.groves, target).ok()?;
    let remaining = r
        .processes
        .records()
        .iter()
        .filter(|p| !p.cgroup.starts_with(&path))
        .cloned()
        .collect();
    r.processes = ProcSnapshot::new(r.processes.at(), remaining).ok()?;
    r.tasks.retain(|id, _| r.processes.lookup(*id).is_some());
    r.cgroups.cgroups.retain(|g| !g.path.starts_with(&path));
    let mut next = Directory::from_port(&service);
    for (key, grove) in &mut next.running {
        grove.activity = r.groves.running.get(key)?.activity.clone();
    }
    r.groves = next;
    r.processor.minute = Default::default();
    r.quiet = false;
    Some(())
}

/// Simulate the next sample after a lifecycle request for the grove currently shown under `key`.
pub fn after_stop(r: &mut Readings, key: &GroveKey) -> Option<()> {
    let target = r.groves.stop_target(key)?;
    after_stop_target(r, &target)
}
