//! The adapter against fixture trees, with the same suite the fakes pass, and against the real
//! `/proc` of the test process.

use std::fs;
use std::path::Path;

use alder_proc::{
    Bytes, CgroupPath, CgroupRecord, CgroupSnapshot, Cgroups, Command, CpuMicros, Delivery, Millis,
    Pid, ProcRecord, ProcessRef, Procs, Signal, Signals, StartTime, Usage, conformance,
};
use alder_procfs::{CgroupFs, ProcFs};

fn cg(text: &str) -> CgroupPath {
    CgroupPath::parse(text).unwrap()
}

fn record(pid: u32, start: u64, parent: Option<u32>, command: &str, cgroup: &str) -> ProcRecord {
    ProcRecord {
        process: ProcessRef::new(Pid::new(pid), StartTime::new(start)),
        parent: parent.map(Pid::new),
        command: Command::new(command),
        cgroup: cg(cgroup),
        usage: Usage {
            cpu: CpuMicros::new(u64::from(pid) * 10_000),
            memory: Bytes::new(u64::from(pid) * 1024),
            read: Some(Bytes::new(u64::from(pid) * 7)),
            written: Some(Bytes::new(u64::from(pid) * 11)),
            net_rx: None,
            net_tx: None,
        },
    }
}

/// Writes a process the way the kernel presents it.
fn write_process(root: &Path, r: &ProcRecord, comm: &str) {
    let dir = root.join(r.process.pid.get().to_string());
    fs::create_dir_all(&dir).unwrap();
    let ticks = r.usage.cpu.get() / 10_000;
    fs::write(
        dir.join("stat"),
        format!(
            "{} ({}) S {} 1 1 0 -1 4194560 100 0 0 0 {} 0 0 0 20 0 1 0 {} 123456 78 18446744073709551615\n",
            r.process.pid.get(),
            comm,
            r.parent.map_or(0, Pid::get),
            ticks,
            r.process.start.get(),
        ),
    )
    .unwrap();
    fs::write(
        dir.join("status"),
        format!(
            "Name:\t{comm}\nVmRSS:\t{} kB\nThreads:\t1\n",
            r.usage.memory.get() / 1024
        ),
    )
    .unwrap();
    fs::write(
        dir.join("io"),
        format!(
            "rchar: 1\nwchar: 2\nsyscr: 3\nsyscw: 4\nread_bytes: {}\nwrite_bytes: {}\n",
            r.usage.read.map_or(0, Bytes::get),
            r.usage.written.map_or(0, Bytes::get)
        ),
    )
    .unwrap();
    fs::write(dir.join("cgroup"), format!("0::{}\n", r.cgroup)).unwrap();
    let mut cmdline = Vec::new();
    for arg in r.command.as_str().split(' ') {
        cmdline.extend_from_slice(arg.as_bytes());
        cmdline.push(0);
    }
    fs::write(dir.join("cmdline"), cmdline).unwrap();
}

fn world() -> Vec<ProcRecord> {
    vec![
        record(
            1,
            5,
            None,
            "/usr/lib/systemd/systemd --user",
            "/user.slice/user-1000.slice/user@1000.service/init.scope",
        ),
        record(
            42,
            900,
            Some(1),
            "firefox --new-window",
            "/user.slice/user-1000.slice/user@1000.service/app.slice/app-gnome-firefox-42.scope",
        ),
        record(
            77,
            901,
            Some(42),
            "bash",
            "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-dev.scope/sub",
        ),
    ]
}

fn fixture() -> (tempfile::TempDir, Vec<ProcRecord>) {
    let dir = tempfile::tempdir().unwrap();
    let world = world();
    for r in &world {
        write_process(dir.path(), r, "comm");
    }
    // Things in /proc that are not processes.
    fs::write(dir.path().join("uptime"), "1 1\n").unwrap();
    fs::create_dir_all(dir.path().join("sys")).unwrap();
    (dir, world)
}

#[test]
fn procfs_passes_the_conformance_suite_over_a_fixture() {
    let (dir, world) = fixture();
    let mut procs = ProcFs::new(dir.path());
    conformance::procs(&mut procs, &world).unwrap();
}

#[test]
fn the_snapshot_is_stamped_by_the_injected_clock() {
    let (dir, _) = fixture();
    let mut procs = ProcFs::new(dir.path()).with_clock(|| Millis::new(4_000));
    assert_eq!(procs.snapshot().unwrap().at(), Millis::new(4_000));
}

#[test]
fn a_process_that_vanishes_mid_read_is_skipped() {
    let (dir, world) = fixture();
    // pid 99 has a stat but its cgroup file is gone, as when it exits between two reads.
    let extra = record(99, 7, None, "gone", "/x");
    write_process(dir.path(), &extra, "gone");
    fs::remove_file(dir.path().join("99").join("cgroup")).unwrap();
    let snap = ProcFs::new(dir.path()).snapshot().unwrap();
    assert_eq!(snap.records().len(), world.len());
    assert!(snap.lookup(extra.process).is_none());
}

#[test]
fn a_kernel_thread_without_cmdline_or_vmrss_reads_as_its_comm_and_no_memory() {
    let (dir, _) = fixture();
    let kt = record(2, 1, None, "kthreadd", "/");
    write_process(dir.path(), &kt, "kthreadd");
    fs::write(dir.path().join("2").join("cmdline"), "").unwrap();
    fs::write(dir.path().join("2").join("status"), "Name:\tkthreadd\n").unwrap();
    fs::remove_file(dir.path().join("2").join("io")).unwrap();
    let got = ProcFs::new(dir.path()).find(kt.process).unwrap().unwrap();
    assert_eq!(got.command.as_str(), "kthreadd");
    assert_eq!(got.usage.memory, Bytes::new(0));
    assert_eq!(got.usage.read, None, "no io file is absent, not zero");
    assert_eq!(got.usage.written, None);
    assert_eq!(
        got.usage.net_rx, None,
        "/proc has no per-process network count"
    );
}

#[test]
fn a_malformed_file_is_a_typed_error() {
    let (dir, _) = fixture();
    fs::write(dir.path().join("42").join("stat"), "42 (firefox) S garbage").unwrap();
    assert_eq!(
        ProcFs::new(dir.path()).snapshot().err(),
        Some(alder_proc::ProcError::Malformed)
    );
    assert_eq!(
        ProcFs::new(dir.path().join("missing")).snapshot().err(),
        Some(alder_proc::ProcError::Unavailable)
    );
}

#[test]
fn signals_check_the_start_time_first() {
    // A real child, presented under a fixture /proc with a start time we choose.
    let mut child = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    let pid = child.id();
    let dir = tempfile::tempdir().unwrap();
    let live = record(pid, 5_000, None, "sleep 30", "/x");
    write_process(dir.path(), &live, "sleep");
    let reused = ProcessRef::new(live.process.pid, StartTime::new(5_001));

    let mut procfs = ProcFs::new(dir.path());
    // A reused pid receives nothing.
    assert_eq!(procfs.send(reused, Signal::Kill), Ok(Delivery::Gone));
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(
        child.try_wait().unwrap().is_none(),
        "the child must still be running"
    );
    // A pid that is not there receives nothing.
    assert_eq!(
        procfs.send(
            ProcessRef::new(Pid::new(4_000_000), StartTime::new(1)),
            Signal::Kill
        ),
        Ok(Delivery::Gone)
    );
    // The real process is signalled.
    assert_eq!(
        procfs.send(live.process, Signal::Terminate),
        Ok(Delivery::Sent)
    );
    let status = child.wait().unwrap();
    assert!(!status.success());
}

#[test]
fn a_reaped_child_is_gone_and_receives_nothing_through_any_signal() {
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let ghost = record(pid, 5_000, None, "true", "/x");
    write_process(dir.path(), &ghost, "true");
    let mut procfs = ProcFs::new(dir.path());
    for signal in [Signal::Terminate, Signal::Kill] {
        assert_eq!(procfs.send(ghost.process, signal), Ok(Delivery::Gone));
    }
}

fn write_cgroup(mount: &Path, path: &str, cpu: u64, mem: u64, pids: u32, io: &str) {
    let dir = mount.join(path.trim_start_matches('/'));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("cpu.stat"),
        format!("usage_usec {cpu}\nuser_usec 1\nsystem_usec 2\n"),
    )
    .unwrap();
    fs::write(dir.join("memory.current"), format!("{mem}\n")).unwrap();
    fs::write(dir.join("pids.current"), format!("{pids}\n")).unwrap();
    fs::write(dir.join("io.stat"), io).unwrap();
}

#[test]
fn cgroupfs_passes_the_conformance_suite_over_a_fixture() {
    let dir = tempfile::tempdir().unwrap();
    write_cgroup(dir.path(), "/user.slice", 1_000, 4_096, 5, "");
    write_cgroup(
        dir.path(),
        "/user.slice/libpod-dev.scope",
        2_000,
        8_192,
        3,
        "8:0 rbytes=100 wbytes=200 rios=1 wios=2\n8:16 rbytes=1 wbytes=2 rios=0 wios=0\n",
    );
    write_cgroup(
        dir.path(),
        "/user.slice/libpod-dev.scope/inner",
        500,
        100,
        1,
        "",
    );
    // A directory that is not a cgroup is ignored.
    fs::create_dir_all(dir.path().join("user.slice").join("not-a-cgroup")).unwrap();
    // Something outside the base is not read.
    write_cgroup(dir.path(), "/system.slice", 9, 9, 1, "");

    let usage = |cpu, mem, read, written| Usage {
        cpu: CpuMicros::new(cpu),
        memory: Bytes::new(mem),
        read: Some(Bytes::new(read)),
        written: Some(Bytes::new(written)),
        ..Usage::ZERO
    };
    let expected = CgroupSnapshot {
        at: Millis::new(0),
        cgroups: vec![
            CgroupRecord {
                path: cg("/user.slice"),
                usage: usage(1_000, 4_096, 0, 0),
                processes: 5,
            },
            CgroupRecord {
                path: cg("/user.slice/libpod-dev.scope"),
                usage: usage(2_000, 8_192, 101, 202),
                processes: 3,
            },
            CgroupRecord {
                path: cg("/user.slice/libpod-dev.scope/inner"),
                usage: usage(500, 100, 0, 0),
                processes: 1,
            },
        ],
    };
    let mut cgroups = CgroupFs::new(dir.path(), cg("/user.slice"));
    conformance::cgroups(&mut cgroups, &expected).unwrap();
    let snap = cgroups.snapshot().unwrap();
    assert_eq!(snap.cgroups.len(), 3);
    assert!(snap.lookup(&cg("/system.slice")).is_none());
    assert!(CgroupFs::new(dir.path(), cg("/nope")).snapshot().is_err());
}

#[test]
fn the_real_proc_of_the_test_process() {
    let mut procs = ProcFs::new("/proc");
    let first = procs.snapshot().unwrap();
    let me = first
        .records()
        .iter()
        .find(|r| r.process.pid.get() == std::process::id())
        .expect("this process is in /proc");
    assert!(me.usage.memory.get() > 0);
    assert!(!me.command.as_str().is_empty());
    assert!(me.cgroup.depth() < 64);
    // The start time is stable, and find agrees.
    let found = procs.find(me.process).unwrap().unwrap();
    assert_eq!(found.process, me.process);
    // The kernel's counters do not go backwards (a named assumption).
    assert!(found.usage.cpu >= me.usage.cpu);
    // And the attribution of the real system partitions.
    let groups = alder_proc::attribute(&first, &[], &[]).unwrap();
    assert_eq!(groups.total(), first.total());
}

#[test]
fn a_cgroup_without_io_stat_has_no_io_and_an_empty_one_has_zero() {
    let dir = tempfile::tempdir().unwrap();
    write_cgroup(dir.path(), "/user.slice", 1, 1, 1, "");
    write_cgroup(dir.path(), "/user.slice/a", 1, 1, 1, "");
    fs::remove_file(dir.path().join("user.slice").join("a").join("io.stat")).unwrap();
    let snap = CgroupFs::new(dir.path(), cg("/user.slice"))
        .snapshot()
        .unwrap();
    let a = snap.lookup(&cg("/user.slice/a")).unwrap();
    assert_eq!(
        (a.usage.read, a.usage.written),
        (None, None),
        "io not delegated: absent"
    );
    let top = snap.lookup(&cg("/user.slice")).unwrap();
    assert_eq!(
        top.usage.read,
        Some(Bytes::new(0)),
        "an empty io.stat is a real zero"
    );
}
