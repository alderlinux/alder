//! `Procs` and `Signals` over a `/proc` directory.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use alder_proc::machine::{ProcessDetail, ProcessDetails};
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

    fn find(&mut self, process: ProcessRef) -> Result<Option<ProcRecord>, ProcError> {
        Ok(self
            .read_process(process.pid.get())?
            .filter(|r| r.process == process))
    }
}

impl ProcFs {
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
    fn send(&mut self, process: ProcessRef, signal: Signal) -> Result<Delivery, ProcError> {
        let pid = process.pid.get();
        if self.start_of(pid)? != Some(process.start) {
            return Ok(Delivery::Gone);
        }
        let Some(raw) = i32::try_from(pid)
            .ok()
            .and_then(rustix::process::Pid::from_raw)
        else {
            return Ok(Delivery::Gone);
        };
        let sig = match signal {
            Signal::Terminate => rustix::process::Signal::TERM,
            Signal::Kill => rustix::process::Signal::KILL,
        };
        match rustix::process::kill_process(raw, sig) {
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
