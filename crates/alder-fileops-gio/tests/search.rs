//! The conformance suite on a temporary directory (the walk, and the walk with an index that
//! answers or does not), and LocalSearch's own rules.

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use alder_fileops::Path;
use alder_fileops::conformance::{self, SearchItem};
use alder_fileops::search::{IndexUse, LookIn, Matched, Query, Search, SearchEvent, Stop, Why};
use alder_fileops_gio::search::{Ask, Index, IndexError, IndexedFolder, LocalSearch};
use groves_core::location::Roots;

fn roots(home: &std::path::Path) -> Roots {
    Roots {
        home: home.to_path_buf(),
        groves: home.join("Groves"),
    }
}

fn build_dir(items: &[SearchItem]) -> (tempfile::TempDir, Path) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("t");
    fs::create_dir_all(&root).expect("root");
    for item in items {
        match item {
            SearchItem::Folder(p) => fs::create_dir_all(root.join(p)).expect("folder"),
            SearchItem::File(p, text) => {
                if let Some(parent) = root.join(p).parent() {
                    fs::create_dir_all(parent).expect("parent");
                }
                fs::write(root.join(p), text).expect("file");
            }
        }
    }
    let path = Path::parse(&root.to_string_lossy()).expect("path");
    (dir, path)
}

struct Down;
impl Index for Down {
    fn folders(&self) -> Result<Vec<IndexedFolder>, IndexError> {
        Err(IndexError::Unavailable)
    }
    fn candidates(&self, _: &Ask) -> Result<Vec<Path>, IndexError> {
        Err(IndexError::Unavailable)
    }
}

#[test]
fn the_walk_alone_passes_the_suite() {
    let keep = std::cell::RefCell::new(Vec::new());
    let result = conformance::search(
        |items| {
            let (dir, root) = build_dir(items);
            let home = dir.path().to_path_buf();
            keep.borrow_mut().push(dir);
            (LocalSearch::new(roots(&home), None), root)
        },
        std::thread::sleep,
    );
    assert_eq!(result, Ok(()));
}

#[test]
fn an_index_that_is_down_is_walked_around_and_said() {
    let keep = std::cell::RefCell::new(Vec::new());
    let result = conformance::search(
        |items| {
            let (dir, root) = build_dir(items);
            let home = dir.path().to_path_buf();
            keep.borrow_mut().push(dir);
            (LocalSearch::new(roots(&home), Some(Arc::new(Down))), root)
        },
        std::thread::sleep,
    );
    assert_eq!(result, Ok(()));
    let (dir, root) = build_dir(&[SearchItem::File("a.txt", "x")]);
    let s = LocalSearch::new(roots(dir.path()), Some(Arc::new(Down)));
    let run = s.search(Query::new("a", root, LookIn::Names, 5, false).expect("q"));
    let end = wait_end(&run);
    assert_eq!(end.index, IndexUse::Unavailable);
    assert_eq!(end.stop, Stop::Finished);
}

fn wait_end(run: &alder_fileops::SearchRun) -> alder_fileops::End {
    for _ in 0..2000 {
        for e in run.drain() {
            if let SearchEvent::End(end) = e {
                return end;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("no end")
}

/// An index that knows one folder and answers with fixed candidates.
struct Fixed {
    folder: Path,
    settled: bool,
    answers: Vec<Path>,
}
impl Index for Fixed {
    fn folders(&self) -> Result<Vec<IndexedFolder>, IndexError> {
        Ok(vec![IndexedFolder {
            path: self.folder.clone(),
            settled: self.settled,
        }])
    }
    fn candidates(&self, ask: &Ask) -> Result<Vec<Path>, IndexError> {
        Ok(self
            .answers
            .iter()
            .filter(|p| p.starts_with(&ask.under))
            .cloned()
            .collect())
    }
}

#[test]
fn an_indexed_folder_is_answered_checked_and_the_rest_walked() {
    let (dir, root) = build_dir(&[
        SearchItem::File("indexed/Budget.txt", "a"),
        SearchItem::File("indexed/other.txt", "budget here\n"),
        SearchItem::File("elsewhere/budget-two.txt", "b"),
    ]);
    let indexed = Path::parse(&format!("{root}/indexed")).expect("p");
    let gone = Path::parse(&format!("{root}/indexed/stale.txt")).expect("p");
    let index = Fixed {
        folder: indexed.clone(),
        settled: false,
        answers: vec![
            Path::parse(&format!("{root}/indexed/Budget.txt")).expect("p"),
            Path::parse(&format!("{root}/indexed/other.txt")).expect("p"),
            gone,
        ],
    };
    let s = LocalSearch::new(roots(dir.path()), Some(Arc::new(index)));
    let run = s.search(Query::new("budget", root.clone(), LookIn::Both, 10, false).expect("q"));
    let end = wait_end(&run);
    // The run is over; its hits were delivered before the end, but `wait_end` drained them.
    assert_eq!(end.index, IndexUse::Answered);
    assert!(end.covered.contains(&indexed));
    assert!(
        end.not_covered
            .iter()
            .any(|n| n.under == indexed && n.why == Why::StillIndexing)
    );
    assert!(end.accounts_for(&Path::parse(&format!("{root}/elsewhere")).expect("p")));
    assert!(end.accounts_for(&root));

    let run = s.search(Query::new("budget", root.clone(), LookIn::Both, 10, false).expect("q"));
    let mut hits = Vec::new();
    loop {
        match run.next() {
            Some(SearchEvent::Hit(h)) => hits.push(h),
            Some(SearchEvent::End(_)) => break,
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    let mut names: Vec<String> = hits
        .iter()
        .map(|h| h.path.name().map(ToString::to_string).unwrap_or_default())
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["Budget.txt", "budget-two.txt", "other.txt"],
        "the stale candidate is dropped"
    );
    let other = hits
        .iter()
        .find(|h| h.path.to_string().ends_with("other.txt"))
        .expect("other");
    assert!(matches!(&other.matched, Matched::Line { number: 1, span, .. } if *span == (0..6)));
}
