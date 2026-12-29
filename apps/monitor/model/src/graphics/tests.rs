use alder_domain::TemperatureUnit;
use alder_proc::machine::{
    CoreTime, GpuUse, GraphicsClient, GraphicsReading, MachineReading, Megahertz, MemoryReading,
    Millidegrees, Nanos, Percent as MachinePercent, ProcessorReading, Sensor, Temperature, Ticks,
};
use alder_proc::{
    AppKey, Bytes, CgroupPath, CgroupRecord, CgroupSnapshot, Command, Millis, Pid, ProcRecord,
    ProcSnapshot, ProcessRef, StartTime, Usage,
};
use alder_view::{Permille, Trailing};
use proptest::prelude::*;

use crate::graphics::{GraphicsUserKind, deduplicate_clients};
use crate::{Sample, Sampler, fixtures, overview};

fn has_sidebar_row(view: &crate::OverviewView, id: &str) -> bool {
    view.sidebar
        .as_ref()
        .unwrap()
        .sections()
        .iter()
        .flat_map(|s| &s.rows)
        .any(|r| r.id.as_str() == id)
}

#[test]
fn graphics_shared_fixture_populates_chart_figures_clients_and_shared_note() {
    let readings = fixtures::graphics_shared().unwrap();
    let view = overview(&readings);
    assert!(has_sidebar_row(&view, "gpu"));

    // Overview and Graphics page share the exact same underlying readings.
    let card = view.graphics.as_ref().unwrap();
    let page = view.graphics_page.as_ref().unwrap().as_ref().unwrap();
    assert_eq!(card.name, page.name);
    assert_eq!(card.busy, page.figures.in_use);
    assert_eq!(card.temperature, page.figures.temperature);
    assert_eq!(page.name.as_str(), "Radeon 890M");
    assert_eq!(page.figures.in_use.to_string(), "12%");

    // Chart has solid Graphics + dashed Video memory because denominator (8 GB) is present.
    let chart = page.chart.as_ref().unwrap();
    assert_eq!(chart.chart.lines.len(), 2);
    assert!(!chart.chart.lines[0].dashed);
    assert!(chart.chart.lines[1].dashed);
    assert_eq!(chart.video_memory.unwrap().to_string(), "1.1 GB");

    // Figures: memory, speed, temperature (C & F via alder_domain::quantity::temperature), driver.
    let mem = page.figures.memory.unwrap();
    assert_eq!(mem.used.to_string(), "1.1 GB");
    assert_eq!(mem.total.unwrap().to_string(), "8 GB");
    assert!(mem.shared);
    assert_eq!(page.figures.speed, Some(Megahertz::new(1_200)));
    assert_eq!(page.figures.max_speed, Some(Megahertz::new(2_900)));
    assert_eq!(
        page.figures
            .temperature_text(TemperatureUnit::Celsius)
            .unwrap()
            .to_string(),
        "64 °C"
    );
    assert_eq!(
        page.figures
            .temperature_text(TemperatureUnit::Fahrenheit)
            .unwrap()
            .to_string(),
        "147 °F"
    );
    assert_eq!(
        page.figures.driver.as_ref().map(|t| t.as_str()),
        Some("amdgpu")
    );
    assert_eq!(
        page.figures.kernel.as_ref().map(|t| t.as_str()),
        Some("kernel 6.18")
    );

    // Shared-memory note shown on positive evidence.
    let note = page.shared_memory_note.as_ref().unwrap();
    assert!(note.text.as_str().contains("1.1 GB"));
    assert!(note.text.as_str().contains("32 GB"));

    // "Using the graphics": shell & KWin first, then Chrome, then VS Code.
    let rows: Vec<_> = page
        .users
        .iter()
        .map(|u| {
            (
                u.row.title.as_str(),
                u.row.figures[0].text.as_str(),
                u.row.figures[1].text.as_str(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("Alder’s shell and KWin", "4%", "310 MB"),
            ("Chrome", "6%", "540 MB"),
            ("VS Code", "1%", "190 MB"),
        ]
    );
}

proptest! {
    #[test]
    fn mn2_absent_gpu_omits_graphics_page_and_missing_vram_total_omits_trace(
        has_gpu in any::<bool>(),
        has_vram_used in any::<bool>(),
        vram_total in prop::option::of(0u64..16_000_000_000u64),
        shared in any::<bool>(),
        has_speed in any::<bool>(),
        has_temp in any::<bool>(),
        has_driver in any::<bool>(),
    ) {
        let mut r = fixtures::graphics_shared().unwrap();
        if !has_gpu {
            r.graphics = None;
            let view = overview(&r);
            prop_assert!(!has_sidebar_row(&view, "gpu"));
            prop_assert!(view.graphics.is_none());
            prop_assert!(view.graphics_page.unwrap().is_none());
        } else {
            let g = r.graphics.as_mut().unwrap();
            g.memory_used = has_vram_used.then_some(Bytes::new(1_100_000_000));
            g.memory_total = vram_total.map(Bytes::new);
            g.memory_shared = shared;
            g.speed = has_speed.then_some(Megahertz::new(1_200));
            g.temperature = has_temp.then(|| Millidegrees::new(64_000).unwrap());
            g.driver = has_driver.then(|| alder_view::Text::new("amdgpu"));
            let view = overview(&r);
            prop_assert!(has_sidebar_row(&view, "gpu"));
            let page = view.graphics_page.unwrap().unwrap();
            let chart = page.chart.as_ref().unwrap();
            let denominator_present = vram_total.is_some_and(|t| t > 0);
            if denominator_present {
                prop_assert_eq!(chart.chart.lines.len(), 2);
                prop_assert!(chart.chart.lines[1].dashed);
            } else {
                prop_assert_eq!(chart.chart.lines.len(), 1);
                prop_assert!(chart.video_memory.is_none());
            }
            prop_assert_eq!(page.shared_memory_note.is_some(), shared);
            prop_assert_eq!(page.figures.memory.is_some(), has_vram_used);
            prop_assert_eq!(page.figures.speed.is_some(), has_speed);
            prop_assert_eq!(page.figures.temperature.is_some(), has_temp);
            prop_assert_eq!(page.figures.driver.is_some(), has_driver);
        }
    }
}

fn synthetic_sample(
    at_ms: u64,
    graphics: Option<GraphicsReading>,
    procs: Vec<ProcRecord>,
) -> Sample {
    let at = Millis::new(at_ms);
    let mut machine = MachineReading::new(
        at,
        ProcessorReading {
            total: CoreTime {
                busy: Ticks::new(at_ms),
                total: Ticks::new(at_ms.saturating_mul(2)),
            },
            cores: vec![CoreTime {
                busy: Ticks::new(at_ms),
                total: Ticks::new(at_ms.saturating_mul(2)),
            }],
            ..Default::default()
        },
        MemoryReading {
            total: Bytes::new(32_000_000_000),
            available: Bytes::new(16_000_000_000),
            cache: Bytes::new(4_000_000_000),
            swap: None,
            zram: None,
            pressure: None,
        },
    );
    machine.graphics = graphics;
    machine.temperatures.push(Temperature {
        sensor: Sensor::Graphics,
        value: Millidegrees::new(58_000).unwrap(),
    });
    Sample {
        machine,
        processes: ProcSnapshot::new(at, procs).unwrap(),
        details: Default::default(),
        folders: Default::default(),
        cpusets: Default::default(),
        scopes: Some(CgroupSnapshot {
            at,
            cgroups: vec![CgroupRecord {
                path: CgroupPath::parse("/user.slice/app-org.example.Browser-1.scope").unwrap(),
                usage: Usage::ZERO,
                processes: 1,
            }],
        }),
        groves: Default::default(),
        battery: None,
        power_profile: None,
        wifi: None,
        drives: Vec::new(),
        capacity: None,
        viewer: None,
        owner_names: Default::default(),
        now: alder_domain::Timestamp::from_millis(at_ms),
    }
}

#[test]
fn shared_drm_file_descriptors_are_counted_once() {
    let p_kwin = ProcessRef::new(Pid::new(100), StartTime::new(1));
    let p_browser = ProcessRef::new(Pid::new(200), StartTime::new(5));
    let p_reused = ProcessRef::new(Pid::new(200), StartTime::new(99));

    let deduped = deduplicate_clients(&[
        GraphicsClient {
            process: p_browser,
            busy: Nanos::new(100_000_000),
            memory: Some(Bytes::new(500_000_000)),
        },
        // Shared FD for the exact same DRM client — must NOT be summed twice.
        GraphicsClient {
            process: p_browser,
            busy: Nanos::new(100_000_000),
            memory: Some(Bytes::new(500_000_000)),
        },
    ]);
    assert_eq!(deduped.len(), 1);
    assert_eq!(deduped[0].busy, Nanos::new(100_000_000));
    assert_eq!(deduped[0].memory, Some(Bytes::new(500_000_000)));

    let procs = || {
        vec![
            ProcRecord {
                process: p_kwin,
                parent: None,
                command: Command::new("kwin_wayland"),
                cgroup: CgroupPath::root(),
                usage: Usage::ZERO,
            },
            ProcRecord {
                process: p_browser,
                parent: None,
                command: Command::new("browser"),
                cgroup: CgroupPath::parse("/user.slice/app-org.example.Browser-1.scope").unwrap(),
                usage: Usage::ZERO,
            },
        ]
    };

    let mut sampler = Sampler::default();
    let tick1_gpu = GraphicsReading {
        driver: "amdgpu".into(),
        device: Some("Strix [Radeon 890M]".into()),
        usage: GpuUse::Percent(MachinePercent::new(20).unwrap()),
        memory_used: Some(Bytes::new(800_000_000)),
        memory_total: Some(Bytes::new(8_000_000_000)),
        memory_shared: false,
        speed: Some(Megahertz::new(1_100)),
        clients: vec![
            GraphicsClient {
                process: p_kwin,
                busy: Nanos::new(1_000_000_000),
                memory: Some(Bytes::new(200_000_000)),
            },
            GraphicsClient {
                process: p_browser,
                busy: Nanos::new(2_000_000_000),
                memory: Some(Bytes::new(500_000_000)),
            },
            // Duplicate shared FD
            GraphicsClient {
                process: p_browser,
                busy: Nanos::new(2_000_000_000),
                memory: Some(Bytes::new(500_000_000)),
            },
        ],
    };
    sampler.step(Some(synthetic_sample(1_000, Some(tick1_gpu), procs())));

    // Second tick (1 s later): kwin +50 ms (5%), browser +100 ms (10%), duplicated FD + stale PID.
    let tick2_gpu = GraphicsReading {
        driver: "amdgpu".into(),
        device: Some("Strix [Radeon 890M]".into()),
        usage: GpuUse::Percent(MachinePercent::new(15).unwrap()),
        memory_used: Some(Bytes::new(800_000_000)),
        memory_total: Some(Bytes::new(8_000_000_000)),
        memory_shared: false,
        speed: Some(Megahertz::new(1_100)),
        clients: vec![
            GraphicsClient {
                process: p_kwin,
                busy: Nanos::new(1_050_000_000),
                memory: Some(Bytes::new(200_000_000)),
            },
            GraphicsClient {
                process: p_browser,
                busy: Nanos::new(2_100_000_000),
                memory: Some(Bytes::new(500_000_000)),
            },
            GraphicsClient {
                process: p_browser,
                busy: Nanos::new(2_100_000_000),
                memory: Some(Bytes::new(500_000_000)),
            },
            // Reused PID with wrong start time — must be ignored (PS2).
            GraphicsClient {
                process: p_reused,
                busy: Nanos::new(9_000_000_000),
                memory: Some(Bytes::new(900_000_000)),
            },
        ],
    };
    let view = sampler
        .step(Some(synthetic_sample(2_000, Some(tick2_gpu), procs())))
        .unwrap();
    let page = view.graphics_page.unwrap().unwrap();
    assert_eq!(page.name.as_str(), "Radeon 890M");
    assert!(page.shared_memory_note.is_none());
    assert_eq!(page.users.len(), 2);
    assert_eq!(page.users[0].kind, GraphicsUserKind::ShellAndKwin);
    assert_eq!(page.users[0].busy, Permille::new(50).ok());
    assert_eq!(page.users[0].memory, Some(Bytes::new(200_000_000)));
    assert_eq!(
        page.users[1].kind,
        GraphicsUserKind::App(AppKey::new("org.example.Browser"))
    );
    // 10% (100 permille), NOT 20% (double-counted).
    assert_eq!(page.users[1].busy, Permille::new(100).ok());
    assert_eq!(page.users[1].memory, Some(Bytes::new(500_000_000)));
}

#[test]
fn direct_and_interval_gpu_readings_missing_clients_and_resets() {
    let mut sampler = Sampler::default();
    let intel = |busy_ns: u64, elapsed_ns: u64| GraphicsReading {
        driver: "i915".into(),
        device: Some("Intel Iris Xe".into()),
        usage: GpuUse::EngineTime {
            busy: Nanos::new(busy_ns),
            elapsed: Nanos::new(elapsed_ns),
        },
        memory_used: Some(Bytes::new(400_000_000)),
        // Intel fdinfo has no total capacity denominator -> no dashed trace!
        memory_total: None,
        memory_shared: true,
        speed: Some(Megahertz::new(800)),
        clients: Vec::new(),
    };

    // Tick 1: interval GPU has no prior counter -> omitted from sidebar & Overview (MN2).
    let v1 = sampler
        .step(Some(synthetic_sample(
            1_000,
            Some(intel(1_000_000_000, 1_000_000_000)),
            Vec::new(),
        )))
        .unwrap();
    assert!(!has_sidebar_row(&v1, "gpu"));
    assert!(v1.graphics.is_none());
    assert!(v1.graphics_page.unwrap().is_none());

    // Tick 2: +250 ms busy over +1000 ms elapsed -> 25%, no dashed trace, shared note shown, no clients.
    let v2 = sampler
        .step(Some(synthetic_sample(
            2_000,
            Some(intel(1_250_000_000, 2_000_000_000)),
            Vec::new(),
        )))
        .unwrap();
    assert!(has_sidebar_row(&v2, "gpu"));
    let nav = v2.sidebar.as_ref().unwrap();
    let gpu_row = nav
        .sections()
        .iter()
        .flat_map(|s| &s.rows)
        .find(|r| r.id.as_str() == "gpu")
        .unwrap();
    assert!(matches!(&gpu_row.trailing, Trailing::Text(t) if t.as_str() == "25%"));
    let p2 = v2.graphics_page.as_ref().unwrap().as_ref().unwrap();
    assert_eq!(p2.figures.in_use.to_string(), "25%");
    assert_eq!(p2.chart.as_ref().unwrap().chart.lines.len(), 1);
    assert!(p2.chart.as_ref().unwrap().video_memory.is_none());
    assert!(p2.shared_memory_note.is_some());
    assert!(p2.users.is_empty());

    // Tick 3: engine counter reset (busy went backwards) -> omitted (not zero!).
    let v3 = sampler
        .step(Some(synthetic_sample(
            3_000,
            Some(intel(100_000_000, 3_000_000_000)),
            Vec::new(),
        )))
        .unwrap();
    assert!(!has_sidebar_row(&v3, "gpu"));
    assert!(v3.graphics.is_none());
    assert!(v3.graphics_page.unwrap().is_none());

    // Tick 4: recovers with a fresh single-point trace (+500 ms over +1000 ms = 50%).
    let v4 = sampler
        .step(Some(synthetic_sample(
            4_000,
            Some(intel(600_000_000, 4_000_000_000)),
            Vec::new(),
        )))
        .unwrap();
    let p4 = v4.graphics_page.as_ref().unwrap().as_ref().unwrap();
    assert_eq!(p4.figures.in_use.to_string(), "50%");
    assert_eq!(
        p4.chart.as_ref().unwrap().chart.lines[0]
            .series
            .points
            .len(),
        1
    );

    // Tick 5: GPU disappears -> omitted cleanly.
    let v5 = sampler
        .step(Some(synthetic_sample(5_000, None, Vec::new())))
        .unwrap();
    assert!(!has_sidebar_row(&v5, "gpu"));
    assert!(v5.graphics_page.unwrap().is_none());
}
