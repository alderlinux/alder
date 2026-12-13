//! The service's logic over ports: what a call does, in what order, and what it logs. No bus.

use crate::authority::{Authority, EndProcess, WriteFile, authorise};
use crate::process::{Processes, deliver, precheck};
use crate::tree::Tree;
use crate::write::write_file;
use crate::{AdminError, Caller, EtcPath, Expected, Hash, Refusal, SignalKind, admit};

/// What the journal is told. Never the bytes of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Write {
        caller: Caller,
        path: String,
        before: Option<Hash>,
        after: Option<Hash>,
        outcome: String,
    },
    Signal {
        caller: Caller,
        pid: u32,
        start_time: u64,
        signal: String,
        outcome: String,
    },
}

pub trait Journal {
    fn record(&mut self, event: Event);
}

/// Keeps what it is told.
#[derive(Clone, Debug, Default)]
pub struct MemJournal(pub Vec<Event>);

impl Journal for MemJournal {
    fn record(&mut self, event: Event) {
        self.0.push(event);
    }
}

/// The service side of the interface: each call comes with its caller.
pub trait Backend {
    /// `expected` is `""` or a SHA-256 in lower-case hexadecimal; `content` at most 8 MiB. Returns
    /// the SHA-256 of what is on disk now.
    fn write_file(
        &mut self,
        caller: &Caller,
        path: &str,
        expected: &str,
        content: &[u8],
    ) -> Result<String, AdminError>;
    /// `signal` is `terminate` or `kill`. `false` if there is no such process.
    fn signal_process(
        &mut self,
        caller: &Caller,
        pid: u32,
        start_time: u64,
        signal: &str,
    ) -> Result<bool, AdminError>;
}

/// Makes text safe to show in a polkit dialog: control characters become spaces and it is cut.
pub fn display_safe(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(120)
        .collect();
    cleaned
}

/// The real logic over any tree, process table, authority and journal.
pub struct Service<T, P, A, J> {
    pub tree: T,
    pub procs: P,
    pub authority: A,
    pub journal: J,
}

impl<T, P, A, J> Service<T, P, A, J> {
    pub fn new(tree: T, procs: P, authority: A, journal: J) -> Self {
        Self {
            tree,
            procs,
            authority,
            journal,
        }
    }
}

fn outcome<V>(r: &Result<V, AdminError>) -> String {
    match r {
        Ok(_) => "ok".to_owned(),
        Err(AdminError::Refused(x)) => format!("refused: {}", x.code()),
        Err(e) => e.to_string(),
    }
}

impl<T: Tree, P: Processes, A: Authority, J: Journal> Backend for Service<T, P, A, J> {
    fn write_file(
        &mut self,
        caller: &Caller,
        path: &str,
        expected: &str,
        content: &[u8],
    ) -> Result<String, AdminError> {
        let mut before = None;
        let mut after = None;
        let result = self.write_inner(caller, path, expected, content, &mut before, &mut after);
        self.journal.record(Event::Write {
            caller: caller.clone(),
            path: path.chars().take(200).collect(),
            before,
            after,
            outcome: outcome(&result),
        });
        result
    }

    fn signal_process(
        &mut self,
        caller: &Caller,
        pid: u32,
        start_time: u64,
        signal: &str,
    ) -> Result<bool, AdminError> {
        let result = self.signal_inner(caller, pid, start_time, signal);
        self.journal.record(Event::Signal {
            caller: caller.clone(),
            pid,
            start_time,
            signal: signal.chars().take(20).collect(),
            outcome: outcome(&result),
        });
        result
    }
}

impl<T: Tree, P: Processes, A: Authority, J: Journal> Service<T, P, A, J> {
    fn write_inner(
        &mut self,
        caller: &Caller,
        path: &str,
        expected: &str,
        content: &[u8],
        before: &mut Option<Hash>,
        after: &mut Option<Hash>,
    ) -> Result<String, AdminError> {
        let path: EtcPath = admit(path).map_err(AdminError::Refused)?;
        if content.len() > crate::MAX_BYTES {
            return Err(AdminError::Refused(Refusal::TooLarge));
        }
        // What nothing on disk can match is a stale caller, not an authorised one.
        let expected = Expected::parse(expected).ok_or(AdminError::Changed)?;
        let message = format!("Save {}", display_safe(&path.display()));
        let grant = authorise::<WriteFile>(&mut self.authority, caller, &message)?;
        let written = write_file(&mut self.tree, &grant, &path, &expected, content)?;
        *before = written.before;
        *after = Some(written.after.clone());
        Ok(written.after.as_str().to_owned())
    }

    fn signal_inner(
        &mut self,
        caller: &Caller,
        pid: u32,
        start_time: u64,
        signal: &str,
    ) -> Result<bool, AdminError> {
        let kind = SignalKind::parse(signal).map_err(AdminError::Refused)?;
        let Some(info) = precheck(&mut self.procs, pid, start_time)? else {
            return Ok(false);
        };
        let message = format!("End {}", display_safe(&info.name));
        let grant = authorise::<EndProcess>(&mut self.authority, caller, &message)?;
        deliver(&mut self.procs, &grant, pid, start_time, kind)
    }
}
