//! Search for files: one port for Files' type to search (#407), the launcher's files provider and
//! Editor's quick open (#391). The Files RFC chose the index: LocalSearch for the places it
//! indexes and a walk for the rest; the adapter (`alder-search`) does both, and this module is
//! what they and the fake agree on.
//!
//! # The contract
//!
//! - A [`Query`] is text (never empty), the folder searched under (a [`Path`]; each hit carries
//!   its [`Location`], so a grove's file carries its chip), what to look in ([`LookIn`]), a limit
//!   and whether hidden files are shown. [`Search::search`] starts it and returns a
//!   [`SearchRun`]: a stream of [`SearchEvent`]s that is some [`Hit`]s and then exactly one
//!   [`End`].
//! - **A new query cancels the one before it**: an implementation keeps one [`Latest`] and calls
//!   [`Latest::begin`] first. Dropping a [`SearchRun`], or [`SearchRun::cancel`], cancels it too.
//!   A cancelled run still ends, with [`Stop::Cancelled`].
//! - **Ranking is not the port's.** Hits come in the order found (names first, then contents,
//!   folders in name order), and `alder-command`'s one ranking function orders them (KB3).
//! - **The end says what was not covered** (FL8): [`End::covered`] lists the folders whose
//!   entries were searched and [`End::not_covered`] the places that were not, each with a
//!   [`Why`]. Every folder at or under the query's folder is covered, or at or under a place not
//!   covered. Folders the query itself leaves out (hidden ones unless shown, `.git`, anything a
//!   `.gitignore` names) are neither: the query's rules, not a gap.
//! - [`End::index`] says whether an index answered ([`IndexUse`]); with none, everything was
//!   walked and nothing errors.
//!
//! # The rules both sides share
//!
//! Matching is case-insensitive substring ([`find_fold`]). A name hit is a file, folder or link
//! whose name contains the text; a content hit is the first line of a text file (UTF-8, no NUL,
//! at most [`TEXT_BOUND`] bytes) that contains it. A path is a hit at most once, by name first.
//! Links are listed and matched as themselves, never followed. A walk never enters a network
//! place or a phone unless the query's folder is in one ([`Why::NotIndexed`]); it reads each
//! folder's `.gitignore` ([`crate::search_walk::Ignore`] says which patterns).
//!
//! [`MemSearch`] is the fake, over [`MemFs`](crate::MemFs); [`conformance::search`](crate::conformance::search)
//! is the suite every implementation passes.

use std::fmt;
use std::ops::Range;
use std::sync::Mutex;

use groves_core::location::Location;

use crate::details::Cancel;
use crate::events::{Feed, Sender};
use crate::{Entry, Path};

pub use crate::search_mem::MemSearch;
pub use crate::search_walk::{Ignore, Source, find_fold, judge, place_of, visible, walk};

/// Contents are searched only in files of at most this many bytes.
pub const TEXT_BOUND: u64 = 1024 * 1024;

/// Where to look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookIn {
    Names,
    Contents,
    Both,
}

impl LookIn {
    pub fn names(self) -> bool {
        matches!(self, LookIn::Names | LookIn::Both)
    }
    pub fn contents(self) -> bool {
        matches!(self, LookIn::Contents | LookIn::Both)
    }
}

/// Why a query could not be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryError {
    /// The text is empty or only white space.
    EmptyText,
    /// A limit of zero asks for nothing.
    ZeroLimit,
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            QueryError::EmptyText => "nothing to search for",
            QueryError::ZeroLimit => "the limit is zero",
        })
    }
}

impl std::error::Error for QueryError {}

/// What to search for, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    text: String,
    pub under: Path,
    pub look_in: LookIn,
    limit: usize,
    pub show_hidden: bool,
}

impl Query {
    /// `text` is trimmed. [`QueryError::EmptyText`] if nothing is left, [`QueryError::ZeroLimit`]
    /// for a limit of zero.
    pub fn new(
        text: &str,
        under: Path,
        look_in: LookIn,
        limit: usize,
        show_hidden: bool,
    ) -> Result<Query, QueryError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(QueryError::EmptyText);
        }
        if limit == 0 {
            return Err(QueryError::ZeroLimit);
        }
        Ok(Query {
            text: text.to_owned(),
            under,
            look_in,
            limit,
            show_hidden,
        })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The most hits the run delivers.
    pub fn limit(&self) -> usize {
        self.limit
    }
}

/// What matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Matched {
    /// The entry's name; the span is in bytes of the name.
    Name { span: Range<usize> },
    /// A line of the file: its number (from 1), the line, and the span in bytes of the line.
    Line {
        number: usize,
        text: String,
        span: Range<usize>,
    },
}

/// One candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub path: Path,
    pub entry: Entry,
    /// The realm of the path (a grove's file carries its chip).
    pub place: Location,
    pub matched: Matched,
}

/// Why a place was not searched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// No index covers it, and it was not walked (a network place or a phone the query's folder
    /// is not in).
    NotIndexed,
    /// It could not be listed.
    Unreadable,
    /// The index is still reading it, so its answer may be missing files.
    StillIndexing,
    /// The run stopped (the limit, or a cancel) before it was reached, or before its files'
    /// contents were.
    CutShort,
    /// The connection to its network place dropped.
    Disconnected,
}

/// A place the run did not search, and why. It stands for everything under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotCovered {
    pub under: Path,
    pub why: Why,
}

/// How the run stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Finished,
    LimitReached,
    Cancelled,
}

/// What was asked of the index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexUse {
    /// Everything was walked: the index does not cover the folder, or this side has none.
    NoneNeeded,
    /// The index answered for what it covers, and the rest was walked.
    Answered,
    /// There is an index, and it is absent or did not answer: everything was walked.
    Unavailable,
}

/// The last event of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct End {
    pub stop: Stop,
    pub index: IndexUse,
    pub covered: Vec<Path>,
    pub not_covered: Vec<NotCovered>,
}

impl End {
    /// Whether `folder` is covered or under a place not covered. FL8 says it is, for every folder
    /// at or under the query's folder that the query's rules do not leave out.
    pub fn accounts_for(&self, folder: &Path) -> bool {
        self.covered.iter().any(|c| c == folder)
            || self
                .not_covered
                .iter()
                .any(|n| folder.starts_with(&n.under))
    }
}

/// One event of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchEvent {
    Hit(Hit),
    End(End),
}

/// A running search. Dropping it cancels it.
#[derive(Debug)]
pub struct SearchRun {
    events: Feed<SearchEvent>,
    cancel: Cancel,
}

impl SearchRun {
    /// A connected pair for implementations: the sender they publish to, and the run they return.
    /// `cancel` is the one [`Latest::begin`] gave.
    pub fn channel(cancel: Cancel) -> (Sender<SearchEvent>, SearchRun) {
        let (tx, events) = Feed::channel();
        (tx, SearchRun { events, cancel })
    }

    /// The next event if one is waiting; never blocks.
    pub fn next(&self) -> Option<SearchEvent> {
        self.events.next()
    }

    /// Every event waiting, oldest first.
    pub fn drain(&self) -> Vec<SearchEvent> {
        self.events.drain()
    }

    /// Asks the run to stop. It still delivers its [`End`].
    pub fn cancel(&self) {
        self.cancel.cancel();
    }
}

impl Drop for SearchRun {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// The search port.
pub trait Search {
    /// Starts `query`, cancelling the run before it. Never blocks: events arrive as the run
    /// finds them, then exactly one [`SearchEvent::End`]. Never errors: an index that is absent
    /// or not answering is walked around and said so in [`End::index`].
    fn search(&self, query: Query) -> SearchRun;
}

/// "A new query cancels the one before it", for implementations: keep one, call
/// [`Latest::begin`] at the start of every search.
#[derive(Debug, Default)]
pub struct Latest(Mutex<Option<Cancel>>);

impl Latest {
    pub fn new() -> Latest {
        Latest::default()
    }

    /// Cancels the previous run and returns the [`Cancel`] of the new one.
    pub fn begin(&self) -> Cancel {
        let next = Cancel::new();
        let mut slot = match self.0.lock() {
            Ok(slot) => slot,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(previous) = slot.replace(next.clone()) {
            previous.cancel();
        }
        next
    }
}
