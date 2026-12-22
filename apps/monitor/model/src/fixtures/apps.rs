//! 14c is a different observation from 14: keep its counters independent.
use super::*;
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

/// Simulate the next sample after a lifecycle request. Never contact the session
/// service for a fixture, even if the user has a real grove of the same name.
pub fn after_stop(r: &mut Readings, key: &GroveKey) -> Option<()> {
    let has = |name: &str| r.groves.inactive.iter().any(|g| g.key.as_str() == name);
    let service: FakeGroves = port::service(has("docs"), has("sandbox"))?;
    let path = &r.groves.running.get(key)?.cgroup;
    for row in &r.groves.inactive {
        service.set_state(
            &GroveName::parse(row.key.as_str()).ok()?,
            groves_core::port::GroveState::Stopped,
            None,
        );
    }
    crate::apps::stop(&service, key).ok()?;
    let remaining = r
        .processes
        .records()
        .iter()
        .filter(|p| !p.cgroup.starts_with(path))
        .cloned()
        .collect();
    r.processes = ProcSnapshot::new(r.processes.at(), remaining).ok()?;
    r.tasks.retain(|id, _| r.processes.lookup(*id).is_some());
    r.cgroups.cgroups.retain(|g| !g.path.starts_with(path));
    let mut next = Directory::from_port(&service);
    for (key, grove) in &mut next.running {
        grove.activity = r.groves.running.get(key)?.activity.clone();
    }
    r.groves = next;
    r.processor.minute = Default::default();
    r.quiet = false;
    Some(())
}
