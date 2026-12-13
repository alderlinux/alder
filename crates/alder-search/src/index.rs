//! What the adapter needs of an index, so the bus side (`bus.rs`) and the recorded answers the
//! tests use are interchangeable.

use std::fmt;

use alder_fileops::Path;
use alder_fileops::search::LookIn;

/// A folder the index reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexedFolder {
    pub path: Path,
    /// Whether the index has finished reading it. `false` while it is still working.
    pub settled: bool,
}

/// One question to the index: files under `under` whose name, or content, may contain `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub text: String,
    pub under: Path,
    pub look_in: LookIn,
    /// The most candidates wanted; an index may return fewer, never more.
    pub limit: usize,
}

/// Why the index could not answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IndexError {
    /// Not on the bus, or not answering in time.
    Unavailable,
    /// It answered with something this adapter does not understand.
    Unreadable(String),
}

impl fmt::Display for IndexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IndexError::Unavailable => f.write_str("the index is not available"),
            IndexError::Unreadable(why) => {
                write!(f, "the index's answer was not understood: {why}")
            }
        }
    }
}

impl std::error::Error for IndexError {}

/// The index, as asked by [`LocalSearch`](crate::LocalSearch). Calls block; the adapter makes
/// them on its own thread.
pub trait Index: Send + Sync {
    /// The folders the index reads, and whether each is settled.
    fn folders(&self) -> Result<Vec<IndexedFolder>, IndexError>;
    /// Candidate files under `ask.under`, which is an indexed folder or inside one.
    fn candidates(&self, ask: &Ask) -> Result<Vec<Path>, IndexError>;
}
