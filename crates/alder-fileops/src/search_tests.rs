use groves_core::location::Roots;

use crate::conformance::{self, SearchItem};
use crate::search::{LookIn, Matched, Query, Search, SearchEvent, Stop, Why};
use crate::search_walk::{Ignore, find_fold};
use crate::{FileSpec, MemFs, MemSearch, Path};

fn roots() -> Roots {
    Roots {
        home: "/home/me".into(),
        groves: "/home/me/Groves".into(),
    }
}

fn build(items: &[SearchItem]) -> (MemSearch, Path) {
    let mut b = MemFs::build().folder("/home/me/t");
    for item in items {
        b = match item {
            SearchItem::Folder(p) => b.folder(&format!("/home/me/t/{p}")),
            SearchItem::File(p, text) => b.file(&format!("/home/me/t/{p}"), FileSpec::text(text)),
        };
    }
    let fs = b.finish().expect("fixture");
    (
        MemSearch::new(&fs, roots()),
        Path::parse("/home/me/t").expect("root"),
    )
}

#[test]
fn the_fake_passes_the_suite() {
    conformance::search(build, |_| {}).expect("conformance");
}

#[test]
fn folding_finds_case_and_reports_bytes() {
    assert_eq!(find_fold("Straße Résumé", "RÉSUMÉ"), Some(8..16));
    assert_eq!(find_fold("abc", ""), None);
    assert_eq!(find_fold("abc", "abcd"), None);
}

#[test]
fn ignore_rules() {
    let i = Ignore::parse("# c\n*.log\n!keep.log\nbuild/\n/top\ndocs/*.tmp\n**/cache\n");
    assert_eq!(i.verdict(&["a", "x.log"], false), Some(true));
    assert_eq!(i.verdict(&["keep.log"], false), Some(false));
    assert_eq!(i.verdict(&["build"], true), Some(true));
    assert_eq!(i.verdict(&["build"], false), None);
    assert_eq!(i.verdict(&["top"], false), Some(true));
    assert_eq!(i.verdict(&["a", "top"], false), None);
    assert_eq!(i.verdict(&["docs", "a.tmp"], false), Some(true));
    assert_eq!(i.verdict(&["x", "docs", "a.tmp"], false), None);
    assert_eq!(i.verdict(&["p", "q", "cache"], true), Some(true));
}

#[test]
fn a_network_place_is_not_walked_unless_asked_for() {
    let fs = MemFs::build()
        .file("/run/user/1000/a.txt", FileSpec::text("x"))
        .folder("/run/user/1000/gvfs/sftp:host=h/dir")
        .file(
            "/run/user/1000/gvfs/sftp:host=h/dir/a.txt",
            FileSpec::text("x"),
        )
        .finish()
        .expect("fixture");
    let s = MemSearch::new(&fs, roots());
    let end_of = |under: &str| {
        let q =
            Query::new("a", Path::parse(under).expect("p"), LookIn::Names, 9, false).expect("q");
        let events = s.search(q).drain();
        let hits = events
            .iter()
            .filter(|e| matches!(e, SearchEvent::Hit(_)))
            .count();
        match events.last() {
            Some(SearchEvent::End(end)) => (hits, end.clone()),
            other => panic!("no end: {other:?}"),
        }
    };
    let (hits, end) = end_of("/run/user/1000");
    assert_eq!(hits, 1, "only the local file");
    let net = Path::parse("/run/user/1000/gvfs/sftp:host=h").expect("p");
    assert!(
        end.not_covered
            .iter()
            .any(|n| n.under == net && n.why == Why::NotIndexed)
    );
    let (hits, end) = end_of("/run/user/1000/gvfs/sftp:host=h");
    assert_eq!(hits, 1, "a query inside the network place walks it");
    assert!(end.not_covered.is_empty());
}

#[test]
fn cancel_after_hits_ends_cancelled_and_says_what_was_left() {
    let (s, root) = build(&[
        SearchItem::File("a1", ""),
        SearchItem::File("a2", ""),
        SearchItem::Folder("later"),
        SearchItem::File("later/a3", ""),
    ]);
    let s = s.cancel_after_hits(1);
    let run = s.search(Query::new("a", root.clone(), LookIn::Names, 9, false).expect("q"));
    let events = run.drain();
    let Some(SearchEvent::End(end)) = events.last() else {
        panic!("no end")
    };
    assert_eq!(end.stop, Stop::Cancelled);
    assert!(end.accounts_for(&root.join(&crate::Name::new("later").expect("n"))));
    assert!(end.not_covered.iter().all(|n| n.why == Why::CutShort));
}

#[test]
fn parent_gitignore_above_under_is_honored_up_to_git_root() {
    let fs = MemFs::build()
        // Rule outside the git repository: must NOT apply inside `repo`.
        .file("/home/me/outer/.gitignore", FileSpec::text("outside.txt\n"))
        .folder("/home/me/outer/repo/.git")
        .file(
            "/home/me/outer/repo/.gitignore",
            FileSpec::text("*.log\nbuild/\nsub/secret.txt\n"),
        )
        .file(
            "/home/me/outer/repo/sub/.gitignore",
            FileSpec::text("!keep.log\n"),
        )
        .folder("/home/me/outer/repo/sub/build")
        .folder("/home/me/outer/repo/sub/nested")
        .file(
            "/home/me/outer/repo/sub/a.log",
            FileSpec::text("needle in log"),
        )
        .file(
            "/home/me/outer/repo/sub/keep.log",
            FileSpec::text("needle in kept log"),
        )
        .file(
            "/home/me/outer/repo/sub/secret.txt",
            FileSpec::text("needle in anchored secret"),
        )
        .file(
            "/home/me/outer/repo/sub/build/out.txt",
            FileSpec::text("needle in ignored folder"),
        )
        .file(
            "/home/me/outer/repo/sub/outside.txt",
            FileSpec::text("needle outside repo gitignore"),
        )
        .file(
            "/home/me/outer/repo/sub/nested/ok.txt",
            FileSpec::text("needle in nested ok"),
        )
        .finish()
        .expect("fixture");

    let search = MemSearch::new(&fs, roots());
    let under = Path::parse("/home/me/outer/repo/sub").expect("under");
    let nested = Path::parse("/home/me/outer/repo/sub/nested").expect("nested");
    let query = Query::new("needle", under.clone(), LookIn::Contents, 50, false).expect("q");
    let events = search.search(query).drain();

    let mut hit_names: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            SearchEvent::Hit(h) => Some(
                h.path
                    .to_string()
                    .trim_start_matches("/home/me/outer/repo/sub/")
                    .to_owned(),
            ),
            SearchEvent::End(_) => None,
        })
        .collect();
    hit_names.sort();
    assert_eq!(hit_names, ["keep.log", "nested/ok.txt", "outside.txt"]);

    let Some(SearchEvent::End(end)) = events.last() else {
        panic!("missing End event");
    };
    assert_eq!(end.stop, Stop::Finished);
    assert!(end.accounts_for(&under));
    assert!(end.accounts_for(&nested));
}

#[test]
fn parent_gitignore_without_git_root_is_honored() {
    let fs = MemFs::build()
        .file("/home/me/proj/.gitignore", FileSpec::text("*.tmp\n"))
        .folder("/home/me/proj/deep/sub")
        .file(
            "/home/me/proj/deep/sub/skip.tmp",
            FileSpec::text("needle tmp"),
        )
        .file(
            "/home/me/proj/deep/sub/keep.txt",
            FileSpec::text("needle txt"),
        )
        .finish()
        .expect("fixture");

    let search = MemSearch::new(&fs, roots());
    let under = Path::parse("/home/me/proj/deep/sub").expect("under");
    let query = Query::new("needle", under.clone(), LookIn::Contents, 50, false).expect("q");
    let events = search.search(query).drain();

    let hits: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            SearchEvent::Hit(h) => Some(h.entry.name.as_str().to_owned()),
            SearchEvent::End(_) => None,
        })
        .collect();
    assert_eq!(hits, ["keep.txt"]);
    let Some(SearchEvent::End(end)) = events.last() else {
        panic!("missing End event");
    };
    assert!(end.accounts_for(&under));
}

#[test]
fn large_file_linear_scan_and_crlf_unicode_matching() {
    // Adversarial pattern: 2000 lines of repeated 'a's (256 KiB total) with CRLF,
    // matching a long repeated-prefix needle only on the final line.
    let mut big = String::with_capacity(300 * 1024);
    let filler = "a".repeat(128);
    for _ in 0..2000 {
        big.push_str(&filler);
        big.push_str("\r\n");
    }
    let needle = format!("{}b", "a".repeat(80));
    big.push_str("prefix ");
    big.push_str(&needle.to_ascii_uppercase());
    big.push_str(" suffix\r\n");

    let fs = MemFs::build()
        .file("/home/me/t/big.txt", FileSpec::text(&big))
        .file(
            "/home/me/t/uni.txt",
            FileSpec::text("hello\nİSTANBUL Kelvin\n"),
        )
        .finish()
        .expect("fixture");

    let search = MemSearch::new(&fs, roots());
    let under = Path::parse("/home/me/t").expect("under");
    let q = Query::new(&needle, under.clone(), LookIn::Contents, 10, false).expect("q");
    let events = search.search(q).drain();
    let hit = events
        .iter()
        .find_map(|e| match e {
            SearchEvent::Hit(h) => Some(h),
            SearchEvent::End(_) => None,
        })
        .expect("expected hit in big.txt");
    match &hit.matched {
        Matched::Line { number, text, span } => {
            assert_eq!(*number, 2001);
            assert!(!text.ends_with('\r'));
            assert_eq!(&text[span.clone()], needle.to_ascii_uppercase());
        }
        other => panic!("expected line match, got {other:?}"),
    }

    // Unicode case folding across non-ASCII -> ASCII ('İ' -> 'i', 'K' -> 'k').
    assert_eq!(find_fold("İSTANBUL", "istanbul"), Some(0..9));
    assert_eq!(find_fold("Kelvin", "kelvin"), Some(0..8));
    let q_uni = Query::new("istanbul", under, LookIn::Contents, 10, false).expect("q");
    let uni_events = search.search(q_uni).drain();
    let uni_hit = uni_events
        .iter()
        .find_map(|e| match e {
            SearchEvent::Hit(h) => Some(h),
            SearchEvent::End(_) => None,
        })
        .expect("expected Unicode hit");
    assert_eq!(uni_hit.entry.name.as_str(), "uni.txt");
    match &uni_hit.matched {
        Matched::Line { number, text, span } => {
            assert_eq!(*number, 2);
            assert_eq!(&text[span.clone()], "İSTANBUL");
        }
        other => panic!("expected line match, got {other:?}"),
    }
}

mod fl8 {
    use super::{Path, roots};
    use crate::search::{LookIn, Query, Search, SearchEvent};
    use crate::{FileSpec, MemFs, MemSearch};
    use proptest::prelude::*;

    fn arb_tree() -> impl Strategy<Value = Vec<(Vec<u8>, String)>> {
        proptest::collection::vec(
            (proptest::collection::vec(0u8..3, 1..4), "[abc \n]{0,12}"),
            0..14,
        )
    }

    proptest! {
        /// FL8: whatever the limit, a cancel or the text, every folder under the root is covered
        /// or under a place the end says was not, hits are at most the limit and never repeat,
        /// and the end is last.
        #[test]
        fn fl8_search_says_what_it_missed(
            tree in arb_tree(),
            text in "[abc]{1,2}",
            limit in 1usize..8,
            cancel in proptest::option::of(1usize..4),
            look in 0u8..3,
        ) {
            let mut b = MemFs::build().folder("/home/me/t");
            let mut folders = vec!["/home/me/t".to_owned()];
            let mut seen = std::collections::BTreeSet::new();
            for (parts, body) in &tree {
                let names: Vec<String> = parts.iter().map(|p| format!("{}{}", ["a", "b", "c"][usize::from(*p)], "x")).collect();
                // Every prefix is a folder, the last part a file; skip a clash of file and folder.
                let mut dir = "/home/me/t".to_owned();
                let (last, init) = names.split_last().expect("one part");
                let mut ok = true;
                for n in init {
                    dir = format!("{dir}/{n}");
                    if seen.contains(&format!("file:{dir}")) { ok = false; break; }
                    if seen.insert(format!("folder:{dir}")) { b = b.folder(&dir); folders.push(dir.clone()); }
                }
                let file = format!("{dir}/{last}");
                if ok && !seen.contains(&format!("folder:{file}")) && seen.insert(format!("file:{file}")) {
                    b = b.file(&file, FileSpec::text(body));
                }
            }
            let fs = b.finish().expect("fixture");
            let mut s = MemSearch::new(&fs, roots());
            if let Some(n) = cancel { s = s.cancel_after_hits(n); }
            let look_in = [LookIn::Names, LookIn::Contents, LookIn::Both][usize::from(look)];
            let root = Path::parse("/home/me/t").expect("root");
            let events = s.search(Query::new(&text, root, look_in, limit, false).expect("q")).drain();
            let Some(SearchEvent::End(end)) = events.last() else { panic!("no end") };
            let hits: Vec<_> = events.iter().filter_map(|e| match e { SearchEvent::Hit(h) => Some(h.path.clone()), SearchEvent::End(_) => None }).collect();
            prop_assert!(hits.len() <= limit);
            let unique: std::collections::BTreeSet<_> = hits.iter().collect();
            prop_assert_eq!(unique.len(), hits.len());
            prop_assert_eq!(events.iter().filter(|e| matches!(e, SearchEvent::End(_))).count(), 1);
            for f in &folders {
                let p = Path::parse(f).expect("folder");
                prop_assert!(end.accounts_for(&p), "{} is not accounted for: {:?}", f, end);
            }
        }
    }
}
