//! When to ask Groves again. A sans-IO machine: the app carries out the one
//! command and reports what came of it (the RFC, "What Monitor does with it").
//!
//! Groves exits thirty seconds after its last window and job, and nothing but
//! a container started or stopped by hand changes a grove while it is away. So
//! the rows of the last answer are kept, and Groves is asked again (which starts
//! it) only when an announcement or the process table says they are out of date.
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use alder_proc::{CgroupPath, Millis, ProcSnapshot};

use crate::Directory;

/// The least time between two asks that only the process table prompted.
pub const RETRY: Millis = Millis::new(10_000);

fn is_hex_64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The Podman container scopes of the user's own manager that hold a process,
/// cut at the scope. `conmon` runs beside its container, not in it.
pub fn containers(processes: &ProcSnapshot) -> BTreeSet<CgroupPath> {
    processes
        .records()
        .iter()
        .filter_map(|p| {
            let segments = p.cgroup.segments();
            let user = segments.iter().position(|s| s.starts_with("user@"))?;
            let scope = segments.iter().position(|s| {
                is_hex_64(s)
                    || (s.starts_with("libpod-")
                        && s.ends_with(".scope")
                        && !s.starts_with("libpod-conmon-"))
            })?;
            if scope <= user {
                return None;
            }
            let prefix = segments.get(..=scope)?;
            CgroupPath::parse(&format!("/{}", prefix.join("/"))).ok()
        })
        .collect()
}

/// What came of an ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// `List` and `Resources` agreed.
    Rows(Directory),
    /// The two replies were taken either side of a change.
    Torn,
    /// Groves did not answer.
    Unreachable,
}

/// What the app saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Monitor's window opened.
    Opened,
    /// `GroveChanged`, `GroveRemoved` or `ResourcesChanged`.
    Announced,
    /// Groves' name gained an owner.
    Appeared,
    /// A reading of the process table, on a monotonic clock.
    Sampled {
        /// When.
        now: Millis,
        /// [`containers`] of that reading.
        containers: BTreeSet<CgroupPath>,
    },
    /// The ask in flight ended.
    Answered(Answer),
}

/// What to do about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Nothing.
    None,
    /// Call `List` and `Resources`, starting Groves if need be.
    Ask,
}

/// The last coherent answer and whether another is due.
#[derive(Clone, Debug, Default)]
pub struct Link {
    directory: Directory,
    asking: bool,
    announced: bool,
    torn: bool,
    asked: Option<Millis>,
    now: Millis,
}

impl Link {
    /// The rows to attribute processes by. Empty until Groves has answered, and
    /// again when it could not.
    pub fn directory(&self) -> &Directory {
        &self.directory
    }

    fn ask(&mut self) -> Command {
        self.asking = true;
        self.announced = false;
        self.torn = false;
        self.asked = Some(self.now);
        Command::Ask
    }

    /// A container no row covers, or a row whose container holds nothing.
    fn outdated(&self, containers: &BTreeSet<CgroupPath>) -> bool {
        let related = |a: &CgroupPath, b: &CgroupPath| a.starts_with(b) || b.starts_with(a);
        let groves = &self.directory.running;
        containers
            .iter()
            .any(|c| !groves.values().any(|g| related(c, &g.cgroup)))
            || groves
                .values()
                .any(|g| !containers.iter().any(|c| related(c, &g.cgroup)))
    }

    /// Advance the machine. At most one ask is ever in flight.
    pub fn step(&mut self, event: Event) -> Command {
        match event {
            Event::Opened | Event::Announced => {
                if self.asking {
                    // The reply on its way may predate this.
                    self.announced = true;
                    Command::None
                } else {
                    self.ask()
                }
            }
            Event::Appeared => {
                if self.asking {
                    self.announced = true;
                    Command::None
                } else {
                    self.ask()
                }
            }
            Event::Sampled { now, containers } => {
                self.now = now;
                let due = self.asked.is_none_or(|at| now.saturating_sub(at) >= RETRY);
                if !self.asking && due && (self.torn || self.outdated(&containers)) {
                    self.ask()
                } else {
                    Command::None
                }
            }
            Event::Answered(answer) => {
                self.asking = false;
                match answer {
                    Answer::Rows(directory) => self.directory = directory,
                    Answer::Torn => self.torn = true,
                    Answer::Unreachable => self.directory = Directory::default(),
                }
                if self.announced {
                    self.ask()
                } else {
                    Command::None
                }
            }
        }
    }
}
