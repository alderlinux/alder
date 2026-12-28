//! Against a running LocalSearch on the session bus. Skipped unless `ALDER_SEARCH_LIVE` names a
//! folder the index covers and that holds a file called `Budget-2027.txt`; run by hand (see
//! docs/evidence/apps/files/search-localsearch.md).

use std::time::Duration;

use alder_fileops::Path;
use alder_fileops::search::{IndexUse, LookIn, Query, Search, SearchEvent};
use alder_fileops_gio::search::{Ask, BusIndex, Index, LocalSearch};
use groves_core::location::Roots;

#[test]
fn live_localsearch() {
    let Ok(folder) = std::env::var("ALDER_SEARCH_LIVE") else {
        return;
    };
    let under = Path::parse(&folder).expect("folder");
    let index = BusIndex;
    let folders = index.folders().expect("folders");
    println!("indexed folders: {folders:?}");
    assert!(
        folders.iter().any(|f| under.starts_with(&f.path)),
        "the folder is indexed"
    );
    let ask = Ask {
        text: "budget".to_owned(),
        under: under.clone(),
        look_in: LookIn::Names,
        limit: 20,
    };
    let found = index.candidates(&ask).expect("candidates");
    println!("candidates: {found:?}");
    assert!(
        found
            .iter()
            .any(|p| p.to_string().ends_with("Budget-2027.txt"))
    );

    let home = std::env::var("HOME").expect("HOME");
    let roots = Roots {
        home: home.clone().into(),
        groves: format!("{home}/Groves").into(),
    };
    let s = LocalSearch::on_session_bus(roots);
    let run = s.search(Query::new("budget", under, LookIn::Both, 20, false).expect("q"));
    let mut hits = Vec::new();
    let end = loop {
        match run.next() {
            Some(SearchEvent::Hit(h)) => hits.push(h),
            Some(SearchEvent::End(e)) => break e,
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    println!(
        "hits: {:?}\nend: {end:?}",
        hits.iter().map(|h| h.path.to_string()).collect::<Vec<_>>()
    );
    assert_eq!(end.index, IndexUse::Answered);
    assert!(
        hits.iter()
            .any(|h| h.path.to_string().ends_with("Budget-2027.txt"))
    );
}

/// With no indexer on the bus the index is unavailable, nothing is started, and the search
/// walks. Run with `ALDER_SEARCH_ABSENT` naming an existing folder while LocalSearch is stopped.
#[test]
fn live_absent_index() {
    let Ok(folder) = std::env::var("ALDER_SEARCH_ABSENT") else {
        return;
    };
    assert!(BusIndex.folders().is_err());
    let under = Path::parse(&folder).expect("folder");
    let roots = Roots {
        home: folder.clone().into(),
        groves: format!("{folder}/Groves").into(),
    };
    let run = LocalSearch::on_session_bus(roots)
        .search(Query::new("budget", under, LookIn::Names, 20, false).expect("q"));
    let end = loop {
        match run.next() {
            Some(SearchEvent::End(e)) => break e,
            Some(SearchEvent::Hit(_)) => {}
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    assert_eq!(end.index, IndexUse::Unavailable);
}
