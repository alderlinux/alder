//! Parsers for the kernel's text. Pure: text in, a typed result out; none of them panics on any
//! input (they are property-tested against arbitrary text).

use alder_proc::{Bytes, CgroupPath, CpuMicros, Pid, StartTime};

/// What was wrong with a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// A line or field that must be there is not.
    Missing(&'static str),
    /// A field that must be a number is not.
    NotANumber(&'static str),
    /// A number that does not fit.
    Overflow(&'static str),
    /// A cgroup path the kernel should not have written.
    BadCgroup,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::Missing(what) => write!(f, "missing {what}"),
            ParseError::NotANumber(what) => write!(f, "{what} is not a number"),
            ParseError::Overflow(what) => write!(f, "{what} overflows"),
            ParseError::BadCgroup => f.write_str("bad cgroup path"),
        }
    }
}

impl std::error::Error for ParseError {}

fn number(text: &str, what: &'static str) -> Result<u64, ParseError> {
    match text.parse::<u64>() {
        Ok(n) => Ok(n),
        Err(_error) => Err(ParseError::NotANumber(what)),
    }
}

/// What `/proc/<pid>/stat` gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stat {
    pub comm: String,
    pub parent: Option<Pid>,
    /// `utime` and `stime`, in clock ticks.
    pub cpu_ticks: u64,
    pub start: StartTime,
}

/// Parses `/proc/<pid>/stat`. The command is between the first `(` and the *last* `)`, since it
/// may contain both; the fields after it are space separated, starting with the state (field 3).
pub fn stat(text: &str) -> Result<Stat, ParseError> {
    let open = text.find('(').ok_or(ParseError::Missing("comm"))?;
    let close = text.rfind(')').ok_or(ParseError::Missing("comm"))?;
    if close <= open {
        return Err(ParseError::Missing("comm"));
    }
    let comm = text
        .get(open.saturating_add(1)..close)
        .ok_or(ParseError::Missing("comm"))?;
    let rest = text
        .get(close.saturating_add(1)..)
        .ok_or(ParseError::Missing("fields"))?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // fields[0] is field 3 (state): ppid is field 4, utime 14, stime 15, starttime 22.
    let field = |n: usize, what: &'static str| -> Result<u64, ParseError> {
        let index = n.checked_sub(3).ok_or(ParseError::Missing(what))?;
        number(fields.get(index).ok_or(ParseError::Missing(what))?, what)
    };
    let ppid = field(4, "ppid")?;
    let utime = field(14, "utime")?;
    let stime = field(15, "stime")?;
    let start = field(22, "starttime")?;
    let parent = u32::try_from(ppid)
        .ok()
        .ok_or(ParseError::Overflow("ppid"))?;
    Ok(Stat {
        comm: comm.to_owned(),
        parent: (parent != 0).then(|| Pid::new(parent)),
        cpu_ticks: utime
            .checked_add(stime)
            .ok_or(ParseError::Overflow("cpu"))?,
        start: StartTime::new(start),
    })
}

/// The resident memory from `/proc/<pid>/status` (`VmRSS`, in kB); kernel threads have none.
pub fn status_rss(text: &str) -> Result<Bytes, ParseError> {
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb = rest
                .trim()
                .strip_suffix("kB")
                .map(str::trim)
                .ok_or(ParseError::Missing("VmRSS unit"))?;
            let bytes = number(kb, "VmRSS")?
                .checked_mul(1024)
                .ok_or(ParseError::Overflow("VmRSS"))?;
            return Ok(Bytes::new(bytes));
        }
    }
    Ok(Bytes::new(0))
}

/// `read_bytes` and `write_bytes` from `/proc/<pid>/io`.
pub fn proc_io(text: &str) -> Result<(Bytes, Bytes), ParseError> {
    let mut read = None;
    let mut written = None;
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("read_bytes:") {
            read = Some(number(v.trim(), "read_bytes")?);
        } else if let Some(v) = line.strip_prefix("write_bytes:") {
            written = Some(number(v.trim(), "write_bytes")?);
        }
    }
    Ok((
        Bytes::new(read.ok_or(ParseError::Missing("read_bytes"))?),
        Bytes::new(written.ok_or(ParseError::Missing("write_bytes"))?),
    ))
}

/// A command line from `/proc/<pid>/cmdline`: the NUL-separated arguments joined by spaces.
/// Empty for kernel threads and zombies, where the caller uses the `comm`.
pub fn cmdline(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.split('\0')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The cgroup v2 path from `/proc/<pid>/cgroup` (the line `0::/path`). A trailing ` (deleted)`
/// is dropped. A process in no v2 hierarchy is [`ParseError::Missing`].
pub fn proc_cgroup(text: &str) -> Result<CgroupPath, ParseError> {
    for line in text.lines() {
        if let Some(path) = line.strip_prefix("0::") {
            let path = path.strip_suffix(" (deleted)").unwrap_or(path);
            return CgroupPath::parse(path).ok().ok_or(ParseError::BadCgroup);
        }
    }
    Err(ParseError::Missing("cgroup v2 line"))
}

/// `usage_usec` from a cgroup's `cpu.stat`.
pub fn cpu_stat(text: &str) -> Result<CpuMicros, ParseError> {
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("usage_usec ") {
            return Ok(CpuMicros::new(number(v.trim(), "usage_usec")?));
        }
    }
    Err(ParseError::Missing("usage_usec"))
}

/// A single-number file (`memory.current`, `pids.current`).
pub fn single_number(text: &str) -> Result<u64, ParseError> {
    number(text.trim(), "value")
}

/// `rbytes` and `wbytes` summed over every device in a cgroup's `io.stat`. An empty file (no
/// device activity yet) is zero.
pub fn io_stat(text: &str) -> Result<(Bytes, Bytes), ParseError> {
    let (mut read, mut written) = (0u64, 0u64);
    for line in text.lines() {
        for field in line.split_whitespace() {
            if let Some(v) = field.strip_prefix("rbytes=") {
                read = read
                    .checked_add(number(v, "rbytes")?)
                    .ok_or(ParseError::Overflow("rbytes"))?;
            } else if let Some(v) = field.strip_prefix("wbytes=") {
                written = written
                    .checked_add(number(v, "wbytes")?)
                    .ok_or(ParseError::Overflow("wbytes"))?;
            }
        }
    }
    Ok((Bytes::new(read), Bytes::new(written)))
}
