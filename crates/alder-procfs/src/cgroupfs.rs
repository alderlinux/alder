//! `Cgroups` over the cgroup v2 mount.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use alder_proc::machine::CgroupCpusets;
use alder_proc::{
    Bytes, CgroupPath, CgroupRecord, CgroupSnapshot, Cgroups, Millis, ProcError, Usage,
};

use crate::parse;

/// How deep below the base to look: slices, services, scopes and a few levels of a container's
/// own tree.
const MAX_DEPTH: usize = 12;

/// Reads cgroup accounting for every cgroup at and below `base` (the user's slice, for Monitor).
pub struct CgroupFs {
    mount: PathBuf,
    base: CgroupPath,
    clock: Box<dyn FnMut() -> Millis + Send>,
}

impl std::fmt::Debug for CgroupFs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CgroupFs")
            .field("mount", &self.mount)
            .field("base", &self.base)
            .finish()
    }
}

impl CgroupFs {
    /// `mount` is `/sys/fs/cgroup` on a real system; `base` is where to start, as a cgroup path.
    pub fn new(mount: impl Into<PathBuf>, base: CgroupPath) -> Self {
        let started = Instant::now();
        Self {
            mount: mount.into(),
            base,
            clock: Box::new(move || {
                Millis::new(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX))
            }),
        }
    }

    pub fn with_clock(mut self, clock: impl FnMut() -> Millis + Send + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }

    fn dir_of(&self, path: &CgroupPath) -> PathBuf {
        let mut dir = self.mount.clone();
        for segment in path.segments() {
            dir.push(segment);
        }
        dir
    }

    fn walk(
        &self,
        path: &CgroupPath,
        depth: usize,
        out: &mut Vec<CgroupRecord>,
    ) -> Result<(), ProcError> {
        let dir = self.dir_of(path);
        if let Some(record) = read_cgroup(&dir, path)? {
            out.push(record);
        } else if depth == 0 {
            return Err(ProcError::Unavailable);
        } else {
            return Ok(());
        }
        if depth >= MAX_DEPTH {
            return Ok(());
        }
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(_) => return Err(ProcError::Unavailable),
        };
        let mut children = Vec::new();
        for entry in entries {
            let Ok(entry) = entry else { continue };
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            if let (true, Some(name)) = (is_dir, entry.file_name().to_str().map(str::to_owned)) {
                children.push(name);
            }
        }
        children.sort();
        for name in children {
            let mut segments = path.segments().to_vec();
            segments.push(name);
            let Ok(child) = CgroupPath::parse(&format!("/{}", segments.join("/"))) else {
                continue;
            };
            self.walk(&child, depth.saturating_add(1), out)?;
        }
        Ok(())
    }
}

fn read(path: &Path) -> Result<Option<String>, ProcError> {
    match fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => Err(ProcError::Malformed),
        Err(_) => Err(ProcError::Unavailable),
    }
}

/// One cgroup directory; `None` if it has no `cpu.stat` (not a cgroup, or removed meanwhile).
fn read_cgroup(dir: &Path, path: &CgroupPath) -> Result<Option<CgroupRecord>, ProcError> {
    let Some(cpu_text) = read(&dir.join("cpu.stat"))? else {
        return Ok(None);
    };
    let cpu = parse::cpu_stat(&cpu_text).map_err(malformed)?;
    let memory = match read(&dir.join("memory.current"))? {
        Some(t) => parse::single_number(&t).map_err(malformed)?,
        None => 0,
    };
    let (read_bytes, written) = match read(&dir.join("io.stat"))? {
        Some(t) => {
            let (r, w) = parse::io_stat(&t).map_err(malformed)?;
            (Some(r), Some(w))
        }
        // `io` is not delegated by default: absent, not zero.
        None => (None, None),
    };
    let processes = match read(&dir.join("pids.current"))? {
        Some(t) => u32::try_from(parse::single_number(&t).map_err(malformed)?).map_err(overflow)?,
        None => 0,
    };
    Ok(Some(CgroupRecord {
        path: path.clone(),
        usage: Usage {
            cpu,
            memory: Bytes::new(memory),
            read: read_bytes,
            written,
            net_rx: None,
            net_tx: None,
        },
        processes,
    }))
}

impl CgroupFs {
    /// `cpuset.cpus.effective` of every cgroup at and below the base that has the file.
    fn walk_cpusets(&self, path: &CgroupPath, depth: usize, out: &mut CgroupCpusets) {
        let dir = self.dir_of(path);
        if let Ok(text) = fs::read_to_string(dir.join("cpuset.cpus.effective"))
            && let Some(set) = crate::machine_parse::cpu_list(&text)
        {
            out.insert(path.clone(), set);
        }
        if depth >= MAX_DEPTH {
            return;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            return;
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        names.sort();
        for name in names {
            let mut segments = path.segments().to_vec();
            segments.push(name);
            if let Ok(child) = CgroupPath::parse(&format!("/{}", segments.join("/"))) {
                self.walk_cpusets(&child, depth.saturating_add(1), out);
            }
        }
    }
}

impl Cgroups for CgroupFs {
    fn cpusets(&mut self) -> Result<CgroupCpusets, ProcError> {
        let mut out = CgroupCpusets::new();
        self.walk_cpusets(&self.base.clone(), 0, &mut out);
        Ok(out)
    }

    fn snapshot(&mut self) -> Result<CgroupSnapshot, ProcError> {
        let at = (self.clock)();
        let mut cgroups = Vec::new();
        self.walk(&self.base.clone(), 0, &mut cgroups)?;
        Ok(CgroupSnapshot { at, cgroups })
    }
}

fn malformed<E>(_error: E) -> ProcError {
    ProcError::Malformed
}

fn overflow<E>(_error: E) -> ProcError {
    ProcError::Overflow
}
