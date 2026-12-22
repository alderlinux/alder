//! `Procs` and `Signals` over a `/proc` directory.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use alder_proc::machine::{ProcessDetail, ProcessDetails, ProcessFolders};
use alder_proc::{
    Command, CpuMicros, Delivery, Millis, Pid, ProcError, ProcRecord, ProcSnapshot, ProcessRef,
    Procs, Signal, Signals, Usage,
};

use crate::parse;

/// Reads processes from `/proc` (or a fixture tree) and signals them.
pub struct ProcFs {
    root: PathBuf,
    ticks_per_second: u64,
    clock: Box<dyn FnMut() -> Millis + Send>,
    pidfds: Box<dyn Pidfds>,
}

impl std::fmt::Debug for ProcFs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProcFs").field("root", &self.root).finish()
    }
}

impl ProcFs {
    /// Reads under `root`, which is `/proc` on a real system. Snapshots are stamped with the
    /// milliseconds since this value was made.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let started = Instant::now();
        Self {
            root: root.into(),
            ticks_per_second: 100,
            pidfds: Box::new(RealPidfds),
            clock: Box::new(move || {
                Millis::new(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX))
            }),
        }
    }

    /// Uses `ticks` for the kernel's `USER_HZ` (100 on Linux).
    pub fn with_ticks_per_second(mut self, ticks: u64) -> Self {
        self.ticks_per_second = ticks.max(1);
        self
    }

    /// Stamps snapshots from this clock instead of the real one (a test's logical clock).
    pub fn with_clock(mut self, clock: impl FnMut() -> Millis + Send + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }

    fn micros_per_tick(&self) -> u64 {
        1_000_000u64
            .checked_div(self.ticks_per_second)
            .unwrap_or(10_000)
    }

    /// Reads one process; `Ok(None)` if it is gone (any file missing for that reason).
    fn read_process(&self, pid: u32) -> Result<Option<ProcRecord>, ProcError> {
        let dir = self.root.join(pid.to_string());
        let Some(stat_text) = read_text(&dir.join("stat"))? else {
            return Ok(None);
        };
        let stat = parse::stat(&stat_text).map_err(malformed)?;
        let Some(cgroup_text) = read_text(&dir.join("cgroup"))? else {
            return Ok(None);
        };
        let cgroup = parse::proc_cgroup(&cgroup_text).map_err(malformed)?;
        let memory = match read_text(&dir.join("status"))? {
            Some(text) => parse::status_rss(&text).map_err(malformed)?,
            None => return Ok(None),
        };
        // A file the user may not read is absent, not zero.
        let (read, written) = match read_text_permitted(&dir.join("io"))? {
            Some(text) => {
                let (r, w) = parse::proc_io(&text).map_err(malformed)?;
                (Some(r), Some(w))
            }
            None => (None, None),
        };
        let cmd = match fs::read(dir.join("cmdline")) {
            Ok(bytes) => parse::cmdline(&bytes),
            Err(e) if gone(&e) => return Ok(None),
            Err(_) => String::new(),
        };
        let command = if cmd.is_empty() {
            stat.comm.clone()
        } else {
            cmd
        };
        let cpu = stat
            .cpu_ticks
            .checked_mul(self.micros_per_tick())
            .ok_or(ProcError::Overflow)?;
        Ok(Some(ProcRecord {
            process: ProcessRef::new(Pid::new(pid), stat.start),
            parent: stat.parent,
            command: Command::new(&command),
            cgroup,
            usage: Usage {
                cpu: CpuMicros::new(cpu),
                memory,
                read,
                written,
                net_rx: None,
                net_tx: None,
            },
        }))
    }

    /// The start time of `pid` now, `None` if it is gone.
    fn start_of(&self, pid: u32) -> Result<Option<alder_proc::StartTime>, ProcError> {
        match read_text(&self.root.join(pid.to_string()).join("stat"))? {
            Some(text) => Ok(Some(parse::stat(&text).map_err(malformed)?.start)),
            None => Ok(None),
        }
    }
}

/// Whether the error means the process (or file) is no longer there.
fn gone(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::NotFound) || e.raw_os_error() == Some(3) // ESRCH: /proc/<pid> files of an exiting process
}

/// Reads a text file; `Ok(None)` if the process has gone.
fn read_text(path: &Path) -> Result<Option<String>, ProcError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if gone(&e) => Ok(None),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => Err(ProcError::Malformed),
        Err(_) => Err(ProcError::Unavailable),
    }
}

/// Like [`read_text`], but a file the user may not read is `Ok(None)` too.
fn read_text_permitted(path: &Path) -> Result<Option<String>, ProcError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if gone(&e) || e.kind() == io::ErrorKind::PermissionDenied => Ok(None),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => Err(ProcError::Malformed),
        Err(_) => Err(ProcError::Unavailable),
    }
}

impl Procs for ProcFs {
    fn snapshot(&mut self) -> Result<ProcSnapshot, ProcError> {
        let at = (self.clock)();
        let entries = fs::read_dir(&self.root).map_err(unavailable)?;
        let mut records = Vec::new();
        for entry in entries {
            let entry = entry.map_err(unavailable)?;
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<u32>().ok())
            else {
                continue;
            };
            if let Some(record) = self.read_process(pid)? {
                records.push(record);
            }
        }
        ProcSnapshot::new(at, records)
    }

    fn details(&mut self) -> Result<ProcessDetails, ProcError> {
        let entries = fs::read_dir(&self.root).map_err(unavailable)?;
        let mut out = ProcessDetails::new();
        for entry in entries.filter_map(Result::ok) {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<u32>().ok())
            else {
                continue;
            };
            // A process that exited, or whose status is unreadable, has no known owner.
            if let Some((process, detail)) = self.read_detail(pid) {
                out.insert(process, detail);
            }
        }
        Ok(out)
    }

    fn folders(&mut self) -> Result<ProcessFolders, ProcError> {
        let entries = fs::read_dir(&self.root).map_err(unavailable)?;
        Ok(entries
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
            .filter_map(|pid| self.read_folder(pid))
            .collect())
    }

    fn find(&mut self, process: ProcessRef) -> Result<Option<ProcRecord>, ProcError> {
        Ok(self
            .read_process(process.pid.get())?
            .filter(|r| r.process == process))
    }
}

impl ProcFs {
    /// The folder of the process `pid` names, read between two readings of its start time so a
    /// reused pid gives none.
    fn read_folder(&self, pid: u32) -> Option<(ProcessRef, std::path::PathBuf)> {
        let start = self.start_of(pid).ok()??;
        let folder = fs::read_link(self.root.join(pid.to_string()).join("cwd")).ok()?;
        (self.start_of(pid).ok()? == Some(start))
            .then(|| (ProcessRef::new(Pid::new(pid), start), folder))
    }

    fn read_detail(&self, pid: u32) -> Option<(ProcessRef, ProcessDetail)> {
        let dir = self.root.join(pid.to_string());
        let start = parse::stat(&fs::read_to_string(dir.join("stat")).ok()?)
            .ok()?
            .start;
        let (owner, threads) =
            crate::machine_parse::status_detail(&fs::read_to_string(dir.join("status")).ok()?)?;
        Some((
            ProcessRef::new(Pid::new(pid), start),
            ProcessDetail { owner, threads },
        ))
    }
}

impl Signals for ProcFs {
    /// PS2, through an opened identity: the process is opened as a `pidfd`, its start time is read
    /// while the handle exists, the handle is shown to still name the pid, and the signal goes
    /// through the handle alone. A pid reused after the open cannot be reached by it. Whatever
    /// cannot be established (no `pidfd_open`, an unreadable `fdinfo`, a malformed `stat`) is an
    /// error and nothing is sent: there is no signal by raw pid.
    fn send(&mut self, process: ProcessRef, signal: Signal) -> Result<Delivery, ProcError> {
        let pid = process.pid.get();
        let Some(handle) = self.pidfds.open(pid)? else {
            return Ok(Delivery::Gone);
        };
        if self.start_of(pid)? != Some(process.start) {
            return Ok(Delivery::Gone);
        }
        if !handle.names_pid(pid)? {
            return Ok(Delivery::Gone);
        }
        handle.signal(signal)
    }
}

/// Opens processes as handles. The real one is `pidfd_open`; a test's is a script.
trait Pidfds: Send {
    /// `Ok(None)` if there is no such process.
    fn open(&mut self, pid: u32) -> Result<Option<Box<dyn Handle>>, ProcError>;
}

/// An opened process: it names one process for as long as it is held.
trait Handle {
    /// Whether the handle still names `pid` (it does not once the process was reaped before the
    /// start time was read, because the pid could then belong to another process).
    fn names_pid(&self, pid: u32) -> Result<bool, ProcError>;
    /// Sends through the handle.
    fn signal(&self, signal: Signal) -> Result<Delivery, ProcError>;
}

struct RealPidfds;

struct Pidfd(std::os::fd::OwnedFd);

impl Pidfds for RealPidfds {
    fn open(&mut self, pid: u32) -> Result<Option<Box<dyn Handle>>, ProcError> {
        let Some(raw) = i32::try_from(pid)
            .ok()
            .and_then(rustix::process::Pid::from_raw)
        else {
            return Ok(None);
        };
        match rustix::process::pidfd_open(raw, rustix::process::PidfdFlags::empty()) {
            Ok(fd) => Ok(Some(Box::new(Pidfd(fd)))),
            Err(e) if e == rustix::io::Errno::SRCH => Ok(None),
            Err(_) => Err(ProcError::Unavailable),
        }
    }
}

impl Handle for Pidfd {
    fn names_pid(&self, pid: u32) -> Result<bool, ProcError> {
        use std::os::fd::AsRawFd;
        let text = fs::read_to_string(format!("/proc/self/fdinfo/{}", self.0.as_raw_fd()))
            .map_err(unavailable)?;
        let named = text
            .lines()
            .find_map(|l| l.strip_prefix("Pid:"))
            .and_then(|v| v.trim().parse::<i64>().ok())
            .ok_or(ProcError::Unavailable)?;
        Ok(named == i64::from(pid))
    }

    fn signal(&self, signal: Signal) -> Result<Delivery, ProcError> {
        let sig = match signal {
            Signal::Terminate => rustix::process::Signal::TERM,
            Signal::Kill => rustix::process::Signal::KILL,
        };
        match rustix::process::pidfd_send_signal(&self.0, sig) {
            Ok(()) => Ok(Delivery::Sent),
            Err(e) if e == rustix::io::Errno::SRCH => Ok(Delivery::Gone),
            Err(_) => Err(ProcError::Unavailable),
        }
    }
}

fn malformed<E>(_error: E) -> ProcError {
    ProcError::Malformed
}

fn unavailable<E>(_error: E) -> ProcError {
    ProcError::Unavailable
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_proc::StartTime;
    use std::sync::{Arc, Mutex};

    type Log = Arc<Mutex<Vec<String>>>;

    /// A scripted kernel: what `open` finds, whether the handle still names the pid, what the
    /// signal does. Every call is logged in order.
    struct Script {
        log: Log,
        open: Result<bool, ProcError>,
        names: Result<bool, ProcError>,
        signal: Result<Delivery, ProcError>,
    }

    struct ScriptHandle {
        log: Log,
        names: Result<bool, ProcError>,
        signal: Result<Delivery, ProcError>,
    }

    impl Pidfds for Script {
        fn open(&mut self, pid: u32) -> Result<Option<Box<dyn Handle>>, ProcError> {
            self.log.lock().unwrap().push(format!("open {pid}"));
            Ok(self.open.clone()?.then(|| {
                Box::new(ScriptHandle {
                    log: self.log.clone(),
                    names: self.names.clone(),
                    signal: self.signal.clone(),
                }) as Box<dyn Handle>
            }))
        }
    }

    impl Handle for ScriptHandle {
        fn names_pid(&self, _pid: u32) -> Result<bool, ProcError> {
            self.log.lock().unwrap().push("names".into());
            self.names.clone()
        }
        fn signal(&self, signal: Signal) -> Result<Delivery, ProcError> {
            self.log.lock().unwrap().push(format!("signal {signal:?}"));
            self.signal.clone()
        }
    }

    fn fixture(start: u64) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("42");
        fs::create_dir_all(&p).unwrap();
        fs::write(
            p.join("stat"),
            format!("42 (x) S 1 0 0 0 0 0 0 0 0 0 0 0 0 0 20 0 1 0 {start} 0 0\n"),
        )
        .unwrap();
        dir
    }

    fn scripted(
        dir: &Path,
        open: Result<bool, ProcError>,
        names: Result<bool, ProcError>,
        signal: Result<Delivery, ProcError>,
    ) -> (ProcFs, Log) {
        let log = Log::default();
        let mut p = ProcFs::new(dir);
        p.pidfds = Box::new(Script {
            log: log.clone(),
            open,
            names,
            signal,
        });
        (p, log)
    }

    fn run(
        start_on_disk: u64,
        open: Result<bool, ProcError>,
        names: Result<bool, ProcError>,
        signal: Result<Delivery, ProcError>,
    ) -> (Result<Delivery, ProcError>, Vec<String>) {
        let dir = fixture(start_on_disk);
        let (mut p, log) = scripted(dir.path(), open, names, signal);
        let r = p.send(
            ProcessRef::new(Pid::new(42), StartTime::new(7)),
            Signal::Kill,
        );
        let l = log.lock().unwrap().clone();
        (r, l)
    }

    #[test]
    fn delivery_is_open_then_verify_then_signal_through_the_handle() {
        let (r, log) = run(7, Ok(true), Ok(true), Ok(Delivery::Sent));
        assert_eq!(r, Ok(Delivery::Sent));
        assert_eq!(log, ["open 42", "names", "signal Kill"]);
    }

    #[test]
    fn a_start_time_that_changed_sends_nothing() {
        let (r, log) = run(8, Ok(true), Ok(true), Ok(Delivery::Sent));
        assert_eq!(r, Ok(Delivery::Gone));
        assert_eq!(log, ["open 42"]);
    }

    #[test]
    fn a_handle_that_no_longer_names_the_pid_sends_nothing() {
        let (r, log) = run(7, Ok(true), Ok(false), Ok(Delivery::Sent));
        assert_eq!(r, Ok(Delivery::Gone));
        assert_eq!(log, ["open 42", "names"]);
    }

    #[test]
    fn no_such_process_is_gone_and_a_vanished_one_is_gone() {
        assert_eq!(
            run(7, Ok(false), Ok(true), Ok(Delivery::Sent)).0,
            Ok(Delivery::Gone)
        );
        assert_eq!(
            run(7, Ok(true), Ok(true), Ok(Delivery::Gone)).0,
            Ok(Delivery::Gone)
        );
    }

    #[test]
    fn what_cannot_be_established_fails_closed_without_a_signal() {
        let (r, log) = run(7, Err(ProcError::Unavailable), Ok(true), Ok(Delivery::Sent));
        assert_eq!(r, Err(ProcError::Unavailable));
        assert_eq!(log, ["open 42"]);
        let (r, log) = run(7, Ok(true), Err(ProcError::Unavailable), Ok(Delivery::Sent));
        assert_eq!(r, Err(ProcError::Unavailable));
        assert!(!log.iter().any(|l| l.starts_with("signal")));
        // An unreadable start time is an error, not a guess.
        let dir = fixture(7);
        fs::write(dir.path().join("42").join("stat"), "garbage").unwrap();
        let (mut p, log) = scripted(dir.path(), Ok(true), Ok(true), Ok(Delivery::Sent));
        let r = p.send(
            ProcessRef::new(Pid::new(42), StartTime::new(7)),
            Signal::Terminate,
        );
        assert_eq!(r, Err(ProcError::Malformed));
        assert!(!log.lock().unwrap().iter().any(|l| l.starts_with("signal")));
    }
}
