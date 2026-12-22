//! The real side of `alder-fileops`' [`Search`]: [`LocalSearch`] answers from the desktop's index
//! (LocalSearch, with TinySPARQL, asked over the session bus) for the folders it indexes and
//! walks the disk for the rest, then says what it did not cover.
//!
//! # How a query runs
//!
//! 1. A thread of its own is started, so `search` never blocks, and the run before it is
//!    cancelled ([`Latest`]).
//! 2. The index is asked which folders it reads ([`Index::folders`]). If it cannot be asked,
//!    everything is walked and the end says [`IndexUse::Unavailable`]; nothing errors. The index
//!    is never started, stopped or configured from here.
//! 3. For each indexed folder that is the query's folder, inside it or below it, the index gives
//!    candidates ([`Index::candidates`]). Each is checked against the disk by the rule the walk
//!    uses ([`alder_fileops::search::judge`]), so a stale entry is dropped and a hit carries the
//!    same span and line as a walked one. A folder the index is still reading is answered and
//!    also reported [`Why::StillIndexing`].
//! 4. Everything else under the query's folder is walked ([`walk`]) off the main thread:
//!    `.gitignore` honoured, hidden folders skipped unless shown, names first, then the contents
//!    of text files under [`alder_fileops::TEXT_BOUND`], stopping at the limit or on cancel.
//!    Network places and phones are not entered unless the query's folder is in one.
//!
//! # Named assumptions
//!
//! 1. The index returns what it indexed: a file it does not know of is found only by the walk,
//!    and only where the walk is asked to go (below an indexed folder, nothing is walked).
//! 2. The index does not read `.gitignore`; candidates are filtered by the hidden-file rule only.
//! 3. A content candidate from the index matches whole words; the line shown is the first line
//!    that contains the text as a substring, and a candidate with no such line is dropped.

mod bus;
mod disk;
mod index;
mod local;
mod sparql;

pub use bus::BusIndex;
pub use disk::Disk;
pub use index::{Ask, Index, IndexError, IndexedFolder};
pub use local::LocalSearch;
