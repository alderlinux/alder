//! [`MemSearch`]: the fake of [`Search`], a walk over a copy of a [`MemFs`]. It answers at once
//! (every event is waiting when `search` returns) and has no index, so its [`End::index`] is
//! [`IndexUse::NoneNeeded`]. Tests can cut a run short with [`MemSearch::cancel_after_hits`].

use std::sync::{Arc, Mutex};

use groves_core::location::Roots;

use crate::MemFs;
use crate::search::{End, IndexUse, Latest, Query, Search, SearchEvent, SearchRun, Stop};
use crate::search_walk::walk;

/// A [`Search`] over an in-memory filesystem.
#[derive(Debug)]
pub struct MemSearch {
    fs: MemFs,
    roots: Roots,
    latest: Latest,
    cancel_after: Option<usize>,
    queries: Arc<Mutex<Vec<Query>>>,
}

impl MemSearch {
    /// Searches a copy of `fs` now (later changes to the original are not seen). `roots` say
    /// which paths are in a grove, a drive or a network place.
    pub fn new(fs: &MemFs, roots: Roots) -> MemSearch {
        MemSearch {
            fs: fs.clone(),
            roots,
            latest: Latest::new(),
            cancel_after: None,
            queries: Arc::default(),
        }
    }

    /// Makes every run cancel itself after `n` hits, as if the person had typed another letter.
    #[must_use]
    pub fn cancel_after_hits(mut self, n: usize) -> MemSearch {
        self.cancel_after = Some(n);
        self
    }

    /// The queries received, oldest first.
    pub fn queries(&self) -> Vec<Query> {
        match self.queries.lock() {
            Ok(q) => q.clone(),
            Err(p) => p.into_inner().clone(),
        }
    }
}

impl Search for MemSearch {
    fn search(&self, query: Query) -> SearchRun {
        let cancel = self.latest.begin();
        match self.queries.lock() {
            Ok(mut q) => q.push(query.clone()),
            Err(p) => p.into_inner().push(query.clone()),
        }
        let (tx, run) = SearchRun::channel(cancel.clone());
        let mut hits = 0usize;
        let after = self.cancel_after;
        let walked = walk(&self.fs, &self.roots, &query, &cancel, &[], 0, &mut |hit| {
            hits = hits.saturating_add(1);
            tx.send(SearchEvent::Hit(hit));
            if after.is_some_and(|n| hits >= n) {
                cancel.cancel();
            }
        });
        let stop = if walked.stop == Stop::Finished && cancel.is_cancelled() {
            Stop::Cancelled
        } else {
            walked.stop
        };
        tx.send(SearchEvent::End(End {
            stop,
            index: IndexUse::NoneNeeded,
            covered: walked.covered,
            not_covered: walked.not_covered,
        }));
        run
    }
}
