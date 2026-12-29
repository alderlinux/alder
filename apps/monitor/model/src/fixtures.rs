//! The two Overview readings from `design/mockups/src/monitor.js`. Both go
//! through the same attribution, rates and view functions as other readings.
mod apps;
pub use apps::{after_stop, after_stop_target, apps_groves_down, apps_rust_open};
mod charts;
mod graphics;
pub use graphics::graphics_shared;
mod memory;
pub use memory::memory_building;
mod power;
pub use power::power_battery;
mod processes;
pub use processes::{all_processes, all_processes_selected};
mod processor;
pub use processor::processor_building;
mod startup;
pub use startup::{startup_apps, startup_apps_fake, startup_apps_state};
mod port;

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use alder_domain::{Millis, Timestamp};
use alder_proc::machine::{Megahertz, MemoryReading, Millidegrees, Milliwatts};
use alder_proc::{
    AppKey, Bytes, BytesPerSec, CgroupPath, CgroupRecord, CgroupSnapshot, Cgroups, Command,
    CpuMicros, GroveKey, MemCgroups, MemProcs, Pid, ProcRecord, ProcSnapshot, ProcessRef, Procs,
    StartTime, Usage,
};
use alder_view::{AppIconName, IconName, Permille, Text};

use crate::{
    Activity, App, Battery, BatteryState, Directory, Draw, Graphics, InitialScreen, Network,
    Processor, Readings, RowScale, State, Storage,
};

/// Monitor without any readings.
pub fn empty() -> State {
    State::default()
}

#[cfg(test)]
pub(crate) fn end_waiting_parts() -> Option<(crate::Readings, crate::ending::Ending)> {
    apps::end_waiting()
}

/// `14i`: the tree of `14c` with the Wi-Fi's minute, and with several, a
/// wired connection too.
pub(crate) fn network(name: &str) -> Option<crate::Readings> {
    use crate::network::Traffic;
    let mut r = apps_rust_open()?;
    let swell = |i: u64, period: u64, step: u64| {
        let at = i.checked_rem(period).unwrap_or_default();
        at.min(period.saturating_sub(at)).saturating_mul(step)
    };
    let down: Vec<u64> = (0..59u64)
        .map(|i| {
            swell(i, 23, 350_000)
                .saturating_add(swell(i, 8, 300_000))
                .saturating_add(300_000)
        })
        .chain([2_400_000])
        .collect();
    let up: Vec<u64> = (0..59u64)
        .map(|i| swell(i, 13, 30_000).saturating_add(200_000))
        .chain([180_000])
        .collect();
    // The tree measured what each received; add what it sent.
    let mut records = r.processes.records().to_vec();
    for p in &mut records {
        let sent = match p.command.as_str() {
            "chrome" => 96_000,
            "cargo build --release" => 12_000,
            "system" => 2_000,
            "hugo server" => 3_000,
            _ => continue,
        };
        // Only the first process of a name was given the received figure.
        if p.usage.net_rx.is_some_and(|b| b.get() > 0) {
            p.usage.net_tx = Some(Bytes::new(sent));
        }
    }
    r.processes = alder_proc::ProcSnapshot::new(r.processes.at(), records).ok()?;
    let rate = alder_proc::BytesPerSec::new;
    r.links = vec![Traffic {
        interface: "wlp2s0".to_owned(),
        name: Some("Fen 5 GHz".to_owned()),
        down: Some(rate(2_400_000)),
        up: Some(rate(180_000)),
        down_history: down,
        up_history: up,
    }];
    if name == "network-several" {
        r.links.push(Traffic {
            interface: "enp0s31f6".to_owned(),
            name: None,
            down: Some(rate(12_000)),
            up: Some(rate(4_000)),
            down_history: vec![12_000; 60],
            up_history: vec![4_000; 60],
        });
    }
    Some(r)
}

/// `14h`: the tree of `14c` with a minute of transfers and two drives.
pub(crate) fn storage_drives() -> Option<crate::Readings> {
    use crate::storage::{Drive, Transfers};
    let mut r = apps_rust_open()?;
    // A quiet start, then the build writing in slow swells.
    let swell = |i: u64, period: u64, step: u64| {
        let at = i.checked_rem(period).unwrap_or_default();
        at.min(period.saturating_sub(at)).saturating_mul(step)
    };
    let written: Vec<u64> = (0..59u64)
        .map(|i| match i {
            0..14 => swell(i, 6, 800_000).saturating_add(4_000_000),
            14 => 62_000_000,
            _ => swell(i, 22, 2_200_000)
                .saturating_add(swell(i, 7, 1_500_000))
                .saturating_add(24_000_000),
        })
        .chain([36_000_000])
        .collect();
    let read: Vec<u64> = (0..59u64)
        .map(|i| {
            swell(i, 17, 1_200_000)
                .saturating_add(swell(i, 5, 900_000))
                .saturating_add(7_000_000)
        })
        .chain([1_400_000])
        .collect();
    r.disk = Transfers {
        written: Some(alder_proc::BytesPerSec::new(36_000_000)),
        read: Some(alder_proc::BytesPerSec::new(1_400_000)),
        written_history: written,
        read_history: read,
    };
    let drive = |name: &str, mount: &str, removable, used, total| Drive {
        name: name.to_owned(),
        mount: mount.to_owned(),
        removable,
        used: Bytes::new(used),
        total: Bytes::new(total),
    };
    let mut records = r.processes.records().to_vec();
    for p in &mut records {
        // Eight compilers at 4.5 MB/s each, 36 MB/s together.
        let written = match p.command.as_str() {
            "rustc" => 4_500_000,
            "rust-analyzer" => 1_100_000,
            _ => continue,
        };
        p.usage.written = Some(Bytes::new(written));
    }
    r.processes = alder_proc::ProcSnapshot::new(r.processes.at(), records).ok()?;
    r.drives = vec![
        drive(
            "This laptop",
            "/var",
            false,
            300_000_000_000,
            512_000_000_000,
        ),
        drive(
            "USB stick",
            "/run/media/test/stick",
            true,
            2_000_000_000,
            64_000_000_000,
        ),
    ];
    Some(r)
}

/// A fixture by name, or `None` when there is no such fixture.
pub fn named(name: &str) -> Option<State> {
    if name == "end-waiting" {
        let (readings, ending) = apps::end_waiting()?;
        return Some(State {
            readings: Some(readings),
            ending,
            ..State::default()
        });
    }
    if let "search-results" | "search-empty" = name {
        let query = if name == "search-empty" {
            "xyzzy"
        } else {
            "rust"
        };
        return Some(State {
            readings: Some(apps_rust_open()?),
            query: query.to_owned(),
            ..State::default()
        });
    }
    if name == "startup-apps" {
        return Some(State {
            readings: Some(startup_apps()?),
            startup: startup_apps_state(),
            ..State::default()
        });
    }
    if name == "all-processes" {
        return Some(State {
            readings: Some(all_processes()?),
            process_mode: crate::processes::Mode::AllProcesses,
            selected_process: Some(all_processes_selected()),
            ..State::default()
        });
    }
    let readings = match name {
        "loading" => {
            return Some(State {
                screen: InitialScreen::Loading,
                ..State::default()
            });
        }
        "reading-failed" => {
            return Some(State {
                screen: InitialScreen::ReadingFailed,
                ..State::default()
            });
        }
        "network-connected" | "network-several" => network(name)?,
        "storage-drives" => storage_drives()?,
        "empty" => return Some(empty()),
        "apps-rust-open" => apps_rust_open()?,
        "apps-groves-down" => apps_groves_down()?,
        "processor-building" => processor_building()?,
        "memory-building" => memory_building()?,
        "graphics-shared" => graphics_shared()?,
        "power-battery" => power_battery()?,
        "overview-building" => overview_building()?,
        "overview-quiet" => overview_quiet()?,
        "overview-no-groves" => {
            let mut readings = overview_building()?;
            readings.groves = Directory::from_port(&groves_core::fake::FakeGroves::unavailable());
            readings
        }
        _ => return None,
    };
    Some(State {
        readings: Some(readings),
        ..State::default()
    })
}

/// The mockups show these fan speeds, but fans are not a Monitor source
/// (Monitor RFC, Temperature). Keep them out of the live reading and view.
pub fn reference_fan_rpm(name: &str) -> Option<u32> {
    match name {
        "overview-building" => Some(2_900),
        "overview-quiet" => Some(0),
        _ => None,
    }
}

/// `14-monitor-overview`: a build in rust.
pub fn overview_building() -> Option<Readings> {
    sample(true)
}

/// `14b-monitor-overview-dark`: the same laptop, quiet.
pub fn overview_quiet() -> Option<Readings> {
    sample(false)
}

fn trace(samples: [u16; 61]) -> Option<Vec<Permille>> {
    samples.into_iter().map(|n| Permille::new(n).ok()).collect()
}

fn sample(building: bool) -> Option<Readings> {
    let mut records = Records::default();
    let apps = records.apps(building)?;
    let groves = records.groves(building)?;
    records.add(
        &CgroupPath::root(),
        "system",
        1,
        if building { 0 } else { 252_000 },
        1_400_000_000,
    )?;
    let earlier = alder_proc::Millis::new(1_000);
    let now = alder_proc::Millis::new(2_000);
    let mut previous = records.processes.clone();
    for p in &mut previous {
        p.usage.cpu = CpuMicros::default();
    }
    let mut procs = MemProcs::scripted(vec![
        ProcSnapshot::new(earlier, previous).ok()?,
        ProcSnapshot::new(now, records.processes).ok()?,
    ]);
    let mut previous = records.cgroups.clone();
    for c in &mut previous {
        c.usage.cpu = CpuMicros::default();
    }
    let mut groups = MemCgroups::scripted(vec![
        CgroupSnapshot {
            at: earlier,
            cgroups: previous,
        },
        CgroupSnapshot {
            at: now,
            cgroups: records.cgroups,
        },
    ]);
    Some(Readings {
        details: Default::default(),
        owner_names: Default::default(),
        folders: Default::default(),
        viewer: None,
        tasks: BTreeMap::new(),
        apps,
        groves,
        previous_processes: Some(procs.snapshot().ok()?),
        processes: procs.snapshot().ok()?,
        previous_cgroups: Some(groups.snapshot().ok()?),
        cgroups: groups.snapshot().ok()?,
        now: Timestamp::from_millis(1_800_000_000_000),
        quiet: !building,
        processor: Processor {
            minute: Default::default(),
            name: Some(Text::new("Ryzen")),
            cores: NonZeroU32::new(12)?,
            busy: Some(Permille::new(if building { 580 } else { 70 }).ok()?),
            temperature: Millidegrees::new(if building { 71_000 } else { 48_000 }),
            speed: Some(Megahertz::new(if building { 4_100 } else { 1_600 })),
            uptime: Some(Millis(172_800_000)),
            history: trace(if building {
                charts::BUILDING_CPU
            } else {
                charts::QUIET_CPU
            })?,
        },
        memory: MemoryReading {
            total: Bytes::new(32_000_000_000),
            available: Bytes::new(if building {
                17_600_000_000
            } else {
                22_500_000_000
            }),
            cache: Bytes::new(9_600_000_000),
            swap: None,
            zram: None,
            pressure: None,
        },
        memory_minute: Default::default(),
        graphics: Some(Graphics {
            name: Text::new("Radeon 890M"),
            driver: Some(Text::new("amdgpu")),
            kernel: None,
            busy: Permille::new(if building { 120 } else { 40 }).ok()?,
            temperature: Millidegrees::new(if building { 64_000 } else { 45_000 }),
            speed: Some(Megahertz::new(if building { 1_200 } else { 600 })),
            max_speed: Some(Megahertz::new(2_900)),
            memory_used: Some(Bytes::new(1_100_000_000)),
            memory_total: Some(Bytes::new(8_000_000_000)),
            memory_shared: true,
            history: trace(if building {
                charts::BUILDING_GPU
            } else {
                charts::QUIET_GPU
            })?,
            memory_history: Vec::new(),
            clients: Vec::new(),
            client_notes: BTreeMap::new(),
        }),
        network: Some(Network {
            connection: Some(Text::new("Wi-Fi")),
            name: Some(Text::new("Fen 5 GHz")),
            down: Some(BytesPerSec::new(if building { 2_400_000 } else { 300_000 })),
            up: Some(BytesPerSec::new(if building { 180_000 } else { 24_000 })),
            down_history: trace(if building {
                charts::BUILDING_NET
            } else {
                charts::QUIET_NET
            })?,
            up_history: trace(charts::UP)?,
        }),
        links: Vec::new(),
        disk: Default::default(),
        drives: Vec::new(),
        storage: Some(Storage {
            activity: Some(BytesPerSec::new(if building {
                38_000_000
            } else {
                200_000
            })),
            capacity: Some((Bytes::new(300_000_000_000), Bytes::new(512_000_000_000))),
        }),
        battery: Some(Battery {
            level: Permille::new(820).ok()?,
            state: BatteryState::OnBattery,
            left: Some(Millis(if building { 6_600_000 } else { 22_200_000 })),
            health: None,
            charge_limit: None,
        }),
        draw: Some(Draw {
            power: Milliwatts::new(if building { 31_000 } else { 9_000 }),
        }),
        draw_history: Vec::new(),
        power_profile: None,
        release: Some(Text::new("Alder 26.12.1")),
        startup_apps: Some(6),
        row_scale: RowScale {
            processor: Permille::new(500).ok()?,
            memory: Bytes::new(8_000_000_000),
        },
    })
}

#[derive(Default)]
struct Records {
    processes: Vec<ProcRecord>,
    cgroups: Vec<CgroupRecord>,
}

impl Records {
    // Split a command's measured total among its copies, preserving the
    // remainder. Process references are stable across the two samples.
    fn add(
        &mut self,
        path: &CgroupPath,
        command: &str,
        copies: u32,
        mut micros: u64,
        mut bytes: u64,
    ) -> Option<ProcessRef> {
        let mut last = None;
        for left in (1..=copies).rev() {
            let pid = u32::try_from(self.processes.len()).ok()?.checked_add(1)?;
            let process = ProcessRef::new(Pid::new(pid), StartTime::new(1));
            let cpu = CpuMicros::new(micros.checked_div(u64::from(left))?);
            let memory = Bytes::new(bytes.checked_div(u64::from(left))?);
            micros = micros.checked_sub(cpu.get())?;
            bytes = bytes.checked_sub(memory.get())?;
            let usage = Usage {
                cpu,
                memory,
                ..Usage::ZERO
            };
            self.processes.push(ProcRecord {
                process,
                parent: None,
                command: Command::new(command),
                cgroup: path.clone(),
                usage,
            });
            last = Some(process);
        }
        last
    }

    fn record(&mut self, path: &CgroupPath) -> Option<()> {
        let mut usage = Usage::ZERO;
        let mut processes = 0u32;
        for record in self.processes.iter().filter(|r| r.cgroup.starts_with(path)) {
            usage = usage.checked_add(&record.usage)?;
            processes = processes.checked_add(1)?;
        }
        self.cgroups.push(CgroupRecord {
            path: path.clone(),
            usage,
            processes,
        });
        Some(())
    }

    fn apps(&mut self, building: bool) -> Option<BTreeMap<AppKey, App>> {
        let mut apps = BTreeMap::new();
        // The design leaves the four background apps unnamed. The first
        // two become visible when Groves cannot supply any identities.
        let background = if building { 225_000_000 } else { 175_000_000 };
        let visible = [
            (
                "chrome",
                "web",
                "Chrome",
                23,
                None,
                Some(14),
                624_000,
                372_000,
                4_200_000_000,
            ),
            (
                "vscode",
                "code",
                "VS Code",
                11,
                Some(2),
                None,
                252_000,
                144_000,
                1_600_000_000,
            ),
            (
                "terminal",
                "terminal",
                "Terminal",
                1,
                Some(3),
                None,
                48_000,
                36_000,
                200_000_000,
            ),
            (
                "files",
                "files",
                "Files",
                1,
                Some(2),
                None,
                12_000,
                12_000,
                200_000_000,
            ),
        ];
        let others = [
            ("background-1", "calendar", "Calendar"),
            ("background-2", "mail", "Mail"),
            ("background-3", "clock", "Clock"),
            ("background-4", "music", "Music"),
        ]
        .map(|(key, art, name)| (key, art, name, 1, None, None, 0, 0, background));
        for (key, art, name, copies, windows, tabs, busy, calm, memory) in
            visible.into_iter().chain(others)
        {
            let path = CgroupPath::parse(&format!("/apps/{key}")).ok()?;
            self.add(
                &path,
                key,
                copies,
                if building { busy } else { calm },
                memory,
            )?;
            self.record(&path)?;
            apps.insert(
                AppKey::new(key),
                App {
                    scopes: BTreeSet::from([path]),
                    name: Text::new(name),
                    icon: AppIconName::new(art).ok(),
                    desktop_icon: None,
                    windows,
                    tabs,
                },
            );
        }
        Some(apps)
    }

    fn groves(&mut self, building: bool) -> Option<Directory> {
        let mut directory = port::script(building)?;
        let key = GroveKey::new("rust");
        let rust = directory.running.get(&key)?.cgroup.clone();
        let work = directory
            .running
            .get(&GroveKey::new("work"))?
            .cgroup
            .clone();
        let activity = if building {
            let process = self.add(&rust, "cargo build", 1, 48_000, 500_000_000)?;
            self.add(&rust, "rustc", 8, 5_700_000, 3_400_000_000)?;
            self.add(&rust, "rust-analyzer", 1, 252_000, 1_200_000_000)?;
            Activity::Build {
                process,
                command: Command::new("cargo build --release"),
                started: Timestamp::from_millis(1_799_999_760_000),
            }
        } else {
            self.add(&rust, "rust-analyzer", 1, 12_000, 1_000_000_000)?;
            Activity::Idle
        };
        self.add(
            &work,
            "hugo server",
            1,
            if building { 96_000 } else { 12_000 },
            if building { 770_000_000 } else { 170_000_000 },
        )?;
        self.add(&work, "bash", 3, 0, 30_000_000)?;
        self.record(&rust)?;
        self.record(&work)?;
        directory.running.get_mut(&key)?.activity = activity;
        Some(directory)
    }
}
