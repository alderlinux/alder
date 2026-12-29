//! `14m`: All processes fixture (`all-processes`), 214 processes and 2,816
//! threads, grove chips on attributed grove processes, mixed owners (`test`
//! and `root`), omitted unreadable disk I/O, and one selected `rustc` process.
use super::*;
use alder_proc::machine::{ProcessDetail, Uid};

/// `14m-monitor-all-processes`: flat sortable list matching the 14m mockup.
pub fn all_processes() -> Option<Readings> {
    let mut r = apps_rust_open()?;
    let me = Uid::new(1000);
    let root = Uid::new(0);
    r.viewer = Some(me);
    r.owner_names = BTreeMap::from([(me, Text::new("test")), (root, Text::new("root"))]);

    let rust_cg = r.groves.running.get(&GroveKey::new("rust"))?.cgroup.clone();
    let work_cg = r.groves.running.get(&GroveKey::new("work"))?.cgroup.clone();
    let chrome_cg = r.apps.get(&AppKey::new("chrome"))?.scopes.first()?.clone();
    let code_cg = r.apps.get(&AppKey::new("vscode"))?.scopes.first()?.clone();
    let term_cg = r
        .apps
        .get(&AppKey::new("terminal"))?
        .scopes
        .first()?
        .clone();
    let sys_cg = CgroupPath::root();

    // Build 214 processes with realistic PIDs, CPU, memory, and selective disk I/O.
    let mut procs: Vec<ProcRecord> = Vec::with_capacity(214);
    let make =
        |pid: u32, cg: &CgroupPath, cmd: &str, cpu_us: u64, mem_b: u64, disk_b: Option<u64>| {
            ProcRecord {
                process: ProcessRef::new(Pid::new(pid), StartTime::new(100)),
                parent: Some(Pid::new(1)),
                command: Command::new(cmd),
                cgroup: cg.clone(),
                usage: Usage {
                    cpu: CpuMicros::new(cpu_us),
                    memory: Bytes::new(mem_b),
                    read: disk_b.map(Bytes::new),
                    written: disk_b.map(|_| Bytes::default()),
                    net_rx: None,
                    net_tx: None,
                },
            }
        };

    // Featured top rows matching 14m-monitor-all-processes.
    procs.push(make(
        31842,
        &rust_cg,
        "rustc",
        816_000,
        512_000_000,
        Some(5_000_000),
    ));
    procs.push(make(
        31844,
        &rust_cg,
        "rustc",
        780_000,
        498_000_000,
        Some(4_000_000),
    ));
    procs.push(make(
        31845,
        &rust_cg,
        "rustc",
        768_000,
        470_000_000,
        Some(6_000_000),
    ));
    procs.push(make(
        31847,
        &rust_cg,
        "rustc",
        732_000,
        455_000_000,
        Some(3_000_000),
    ));
    procs.push(make(4410, &chrome_cg, "chrome", 264_000, 610_000_000, None));
    procs.push(make(
        30911,
        &rust_cg,
        "rust-analyzer",
        252_000,
        1_200_000_000,
        Some(1_100_000),
    ));
    procs.push(make(5120, &code_cg, "code", 168_000, 420_000_000, None));
    procs.push(make(
        1302,
        &sys_cg,
        "kwin_wayland",
        132_000,
        280_000_000,
        None,
    ));
    procs.push(make(
        22017,
        &work_cg,
        "hugo",
        96_000,
        210_000_000,
        Some(12_000),
    ));
    procs.push(make(4812, &term_cg, "terminal", 48_000, 120_000_000, None));
    procs.push(make(31790, &rust_cg, "cargo", 48_000, 96_000_000, None));
    procs.push(make(1190, &sys_cg, "pipewire", 36_000, 34_000_000, None));
    procs.push(make(
        612,
        &sys_cg,
        "systemd-journald",
        24_000,
        48_000_000,
        Some(100_000),
    ));
    // Grove init processes (parent None so container_init identifies them).
    procs.push(ProcRecord {
        process: ProcessRef::new(Pid::new(30001), StartTime::new(10)),
        parent: None,
        command: Command::new("init"),
        cgroup: rust_cg.clone(),
        usage: Usage {
            memory: Bytes::new(2_000_000),
            ..Usage::ZERO
        },
    });
    procs.push(ProcRecord {
        process: ProcessRef::new(Pid::new(22001), StartTime::new(10)),
        parent: None,
        command: Command::new("init"),
        cgroup: work_cg.clone(),
        usage: Usage {
            memory: Bytes::new(2_000_000),
            ..Usage::ZERO
        },
    });

    // Remaining processes to reach exactly 214 processes in this sample.
    let mut next_pid = 10_000u32;
    while procs.len() < 214 {
        let pid = next_pid;
        next_pid = next_pid.saturating_add(1);
        let (cg, cmd, mem) = match procs.len() % 4 {
            0 => (&chrome_cg, "chrome", 45_000_000),
            1 => (&code_cg, "code", 38_000_000),
            2 => (&sys_cg, "systemd", 14_000_000),
            _ => (&sys_cg, "kworker", 8_000_000),
        };
        procs.push(make(pid, cg, cmd, 0, mem, None));
    }

    let mut prev = procs.clone();
    for p in &mut prev {
        p.usage.cpu = CpuMicros::default();
        p.usage.read = p.usage.read.map(|_| Bytes::default());
        p.usage.written = p.usage.written.map(|_| Bytes::default());
    }
    r.previous_processes = Some(ProcSnapshot::new(alder_proc::Millis::new(1000), prev).ok()?);
    r.processes = ProcSnapshot::new(alder_proc::Millis::new(2000), procs).ok()?;

    // Assign owners and thread counts summing to exactly 2,816 threads across 214 processes:
    // 214 * 13 = 2,782, plus 34 processes with 14 threads = 2,816!
    r.details = r
        .processes
        .records()
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let owner =
                if p.command.as_str() == "systemd-journald" || p.command.as_str() == "kworker" {
                    root
                } else {
                    me
                };
            let threads = if i < 34 { 14 } else { 13 };
            (p.process, ProcessDetail { owner, threads })
        })
        .collect();
    Some(r)
}

/// Default selected process in `--fixture all-processes` (`rustc` PID 31842).
pub fn all_processes_selected() -> ProcessRef {
    ProcessRef::new(Pid::new(31842), StartTime::new(100))
}
