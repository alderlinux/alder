//! `14g`: the Graphics page fixture (`graphics-shared`) — integrated Radeon 890M
//! with shared system memory, dashed video-memory trace, driver/speed/temperature
//! figures, and attributed shell/KWin and app DRM clients.
use super::*;
use crate::graphics::{GraphicsClientRate, GraphicsUserKind};

/// `14g-monitor-graphics-dark`: Radeon 890M at 12% use, 1.1 of 8 GB shared
/// video memory, 1.2 of 2.9 GHz, 64 °C, amdgpu (kernel 6.18), with Alder's
/// shell and KWin, Chrome, and VS Code drawing.
pub fn graphics_shared() -> Option<Readings> {
    let mut r = overview_building()?;
    // Add kwin_wayland and alder-shell processes under System so the shell/KWin
    // client attribution goes through the exact same ProcessRef path as live ticks.
    let mut records = r.processes.records().to_vec();
    let max_pid = records
        .iter()
        .map(|p| p.process.pid.get())
        .max()
        .unwrap_or(100);
    let kwin_ref = ProcessRef::new(Pid::new(max_pid.checked_add(1)?), StartTime::new(1));
    let shell_ref = ProcessRef::new(Pid::new(max_pid.checked_add(2)?), StartTime::new(1));
    records.push(ProcRecord {
        process: kwin_ref,
        parent: None,
        command: Command::new("kwin_wayland"),
        cgroup: CgroupPath::root(),
        usage: Usage::ZERO,
    });
    records.push(ProcRecord {
        process: shell_ref,
        parent: None,
        command: Command::new("alder-shell"),
        cgroup: CgroupPath::root(),
        usage: Usage::ZERO,
    });
    r.processes = ProcSnapshot::new(r.processes.at(), records).ok()?;

    let chrome_ref = r
        .processes
        .records()
        .iter()
        .find(|p| p.command.as_str() == "chrome")?
        .process;
    let vscode_ref = r
        .processes
        .records()
        .iter()
        .find(|p| p.command.as_str() == "vscode")?
        .process;

    let vram_history: Vec<Permille> = (0..60u64)
        .map(|i| {
            let phase = i % 15;
            let wave = phase.min(15 - phase) * 3;
            let val = 128u16.saturating_add(u16::try_from(wave).unwrap_or(0));
            Permille::new(val).ok()
        })
        .collect::<Option<Vec<_>>>()?;

    let mut client_notes = BTreeMap::new();
    client_notes.insert(
        GraphicsUserKind::ShellAndKwin,
        Text::new("The desk, blur and the overview"),
    );
    client_notes.insert(
        GraphicsUserKind::App(AppKey::new("chrome")),
        Text::new("Video in 2 tabs · hardware decoding"),
    );
    client_notes.insert(
        GraphicsUserKind::App(AppKey::new("vscode")),
        Text::new("Window drawing"),
    );

    let gpu = r.graphics.as_mut()?;
    if gpu.history.len() > 60 {
        gpu.history.drain(..gpu.history.len() - 60);
    }
    gpu.driver = Some(Text::new("amdgpu"));
    gpu.kernel = Some(Text::new("kernel 6.18"));
    gpu.speed = Some(Megahertz::new(1_200));
    gpu.max_speed = Some(Megahertz::new(2_900));
    gpu.memory_shared = true;
    gpu.memory_history = vram_history;
    gpu.clients = vec![
        GraphicsClientRate {
            process: kwin_ref,
            busy: Permille::new(30).ok(),
            memory: Some(Bytes::new(210_000_000)),
        },
        GraphicsClientRate {
            process: shell_ref,
            busy: Permille::new(10).ok(),
            memory: Some(Bytes::new(100_000_000)),
        },
        GraphicsClientRate {
            process: chrome_ref,
            busy: Permille::new(60).ok(),
            memory: Some(Bytes::new(540_000_000)),
        },
        GraphicsClientRate {
            process: vscode_ref,
            busy: Permille::new(10).ok(),
            memory: Some(Bytes::new(190_000_000)),
        },
    ];
    gpu.client_notes = client_notes;
    Some(r)
}
