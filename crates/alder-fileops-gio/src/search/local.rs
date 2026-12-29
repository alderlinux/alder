//! [`LocalSearch`]: the index for what it covers, the walk for the rest.

use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use alder_fileops::Path;
use alder_fileops::search::{
    End, Hit, IndexUse, Latest, NotCovered, Query, Search, SearchEvent, SearchRun, Stop, Why,
    judge, place_of, visible, walk,
};
use groves_core::location::Roots;

use super::disk::Disk;
use super::index::{Ask, Index, IndexedFolder};

/// The real [`Search`].
pub struct LocalSearch {
    roots: Roots,
    index: Option<Arc<dyn Index>>,
    latest: Latest,
    workers: Mutex<Vec<JoinHandle<()>>>,
}

impl LocalSearch {
    /// Asks `index`; `None` walks everything and says the index is unavailable. `roots` say which
    /// paths are in a grove, a drive or a network place.
    pub fn new(roots: Roots, index: Option<Arc<dyn Index>>) -> LocalSearch {
        LocalSearch {
            roots,
            index,
            latest: Latest::new(),
            workers: Mutex::new(Vec::new()),
        }
    }

    fn reap_finished(&self) {
        loop {
            let next = self.workers.lock().ok().and_then(|mut guard| {
                let pos = guard.iter().position(JoinHandle::is_finished)?;
                Some(guard.swap_remove(pos))
            });
            let Some(handle) = next else {
                break;
            };
            let _ = handle.join();
        }
    }

    /// LocalSearch on the session bus.
    pub fn on_session_bus(roots: Roots) -> LocalSearch {
        LocalSearch::new(roots, Some(Arc::new(super::bus::BusIndex)))
    }

    fn spawn_worker(&self, f: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
        let handle = thread::Builder::new()
            .name("alder-search".to_owned())
            .spawn(f)?;
        if let Ok(mut guard) = self.workers.lock() {
            guard.push(handle);
        } else {
            let _ = handle.join();
        }
        Ok(())
    }
}

impl std::fmt::Debug for LocalSearch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LocalSearch")
    }
}

impl Drop for LocalSearch {
    fn drop(&mut self) {
        let handles = match self.workers.get_mut() {
            Ok(vec) => std::mem::take(vec),
            Err(poisoned) => std::mem::take(poisoned.into_inner()),
        };
        for handle in handles {
            let _ = handle.join();
        }
    }
}

impl Search for LocalSearch {
    fn search(&self, query: Query) -> SearchRun {
        self.reap_finished();
        let cancel = self.latest.begin();
        let (tx, run) = SearchRun::channel(cancel.clone());
        let failed = tx.clone();
        let under = query.under.clone();
        let roots = self.roots.clone();
        let index = self.index.clone();
        if self
            .spawn_worker(move || {
                let end = run_query(&query, &roots, index.as_deref(), &cancel, &mut |hit| {
                    tx.send(SearchEvent::Hit(hit));
                });
                tx.send(SearchEvent::End(end));
            })
            .is_err()
        {
            // No thread: the run ends at once, saying nothing was reached.
            failed.send(SearchEvent::End(End {
                stop: Stop::Cancelled,
                index: IndexUse::NoneNeeded,
                covered: Vec::new(),
                not_covered: vec![NotCovered {
                    under,
                    why: Why::CutShort,
                }],
            }));
        }
        run
    }
}

/// The folders to ask the index about: `under` itself if it is in an indexed folder, otherwise
/// the indexed folders below it.
fn relevant(folders: &[IndexedFolder], under: &Path, groves: Option<&Path>) -> Vec<IndexedFolder> {
    // A grove's home is walked, whatever the index says about it.
    if groves.is_some_and(|g| under.starts_with(g)) {
        return Vec::new();
    }
    if let Some(inside) = folders
        .iter()
        .filter(|f| under.starts_with(&f.path))
        .max_by_key(|f| f.path.names().len())
    {
        return vec![IndexedFolder {
            path: under.clone(),
            settled: inside.settled,
        }];
    }
    let mut below: Vec<IndexedFolder> = folders
        .iter()
        .filter(|f| f.path.starts_with(under))
        .cloned()
        .collect();
    below.sort_by_key(|f| f.path.names().len());
    // A folder inside another that is listed is already answered by it.
    let mut kept: Vec<IndexedFolder> = Vec::new();
    for f in below {
        if !kept.iter().any(|k| f.path.starts_with(&k.path)) {
            kept.push(f);
        }
    }
    kept
}

fn run_query(
    query: &Query,
    roots: &Roots,
    index: Option<&dyn Index>,
    cancel: &alder_fileops::Cancel,
    emit: &mut dyn FnMut(Hit),
) -> End {
    let disk = Disk;
    let mut covered: Vec<Path> = Vec::new();
    let mut not_covered: Vec<NotCovered> = Vec::new();
    let mut answered: Vec<Path> = Vec::new();
    let mut found = 0usize;
    let mut index_use = IndexUse::NoneNeeded;
    let groves = Path::parse(&roots.groves.to_string_lossy()).ok();

    if let Some(index) = index {
        match index.folders() {
            Err(_) => index_use = IndexUse::Unavailable,
            Ok(folders) => {
                for folder in relevant(&folders, &query.under, groves.as_ref()) {
                    if cancel.is_cancelled() || found >= query.limit() {
                        break;
                    }
                    let ask = Ask {
                        text: query.text().to_owned(),
                        under: folder.path.clone(),
                        look_in: query.look_in,
                        limit: query.limit().saturating_sub(found),
                    };
                    let Ok(paths) = index.candidates(&ask) else {
                        index_use = IndexUse::Unavailable;
                        continue;
                    };
                    if index_use == IndexUse::NoneNeeded {
                        index_use = IndexUse::Answered;
                    }
                    for path in paths {
                        if found >= query.limit() || cancel.is_cancelled() {
                            break;
                        }
                        if !visible(query, &path) || place_of(&path, roots).grove().is_some() {
                            continue;
                        }
                        let Ok(entry) = disk.stat(&path) else {
                            continue;
                        };
                        let Some(matched) = judge(&disk, query, &path, &entry) else {
                            continue;
                        };
                        found = found.saturating_add(1);
                        emit(Hit {
                            place: place_of(&path, roots),
                            path,
                            entry,
                            matched,
                        });
                    }
                    answered.push(folder.path.clone());
                    covered.push(folder.path.clone());
                    if !folder.settled {
                        not_covered.push(NotCovered {
                            under: folder.path,
                            why: Why::StillIndexing,
                        });
                    }
                }
            }
        }
    }

    let total = std::cell::Cell::new(found);
    let mut counting = |hit: Hit| {
        total.set(total.get().saturating_add(1));
        emit(hit);
    };
    let mut walked = walk(&disk, roots, query, cancel, &answered, found, &mut counting);
    // Groves inside an indexed folder are walked on their own.
    if let Some(g) = groves
        && g.starts_with(&query.under)
        && answered.iter().any(|a| g.starts_with(a))
        && let Ok(inside) = Query::new(
            query.text(),
            g,
            query.look_in,
            query.limit(),
            query.show_hidden,
        )
    {
        let again = walk(
            &disk,
            roots,
            &inside,
            cancel,
            &[],
            total.get(),
            &mut counting,
        );
        if walked.stop == Stop::Finished {
            walked.stop = again.stop;
        }
        walked.covered.extend(again.covered);
        walked.not_covered.extend(again.not_covered);
    }
    covered.extend(walked.covered);
    for n in walked.not_covered {
        if !not_covered.contains(&n) {
            not_covered.push(n);
        }
    }
    End {
        stop: if cancel.is_cancelled() && walked.stop == Stop::Finished {
            Stop::Cancelled
        } else {
            walked.stop
        },
        index: index_use,
        covered,
        not_covered,
    }
}
