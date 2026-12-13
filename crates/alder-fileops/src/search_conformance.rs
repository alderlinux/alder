//! The suite every [`Search`] passes (#768): [`MemSearch`](crate::MemSearch) in this crate's
//! tests, the adapter on a temporary directory. It checks what [`crate::search`] promises, and
//! (FL8) that every folder is accounted for.
//!
//! `build` makes the implementation over a tree of the given [`Item`]s, which it creates under a
//! folder of its own, and returns that folder's [`Path`] and the implementation. Paths in an
//! [`Item`] are relative to that folder.

use std::time::Duration;

use crate::Path;
use crate::search::{
    End, Hit, IndexUse, LookIn, Matched, Query, Search, SearchEvent, SearchRun, Stop, Why,
};

/// A thing the tree is made of.
#[derive(Clone, Copy, Debug)]
pub enum Item {
    Folder(&'static str),
    File(&'static str, &'static str),
}

/// What a run produced.
#[derive(Debug)]
pub struct Outcome {
    pub hits: Vec<Hit>,
    pub end: End,
}

fn collect<P: Fn(Duration)>(run: &SearchRun, pause: &P) -> Result<Outcome, String> {
    let mut hits = Vec::new();
    for _ in 0..4000 {
        for event in run.drain() {
            match event {
                SearchEvent::Hit(hit) => hits.push(hit),
                SearchEvent::End(end) => {
                    if let Some(extra) = run.next() {
                        return Err(format!("an event after the end: {extra:?}"));
                    }
                    return Ok(Outcome { hits, end });
                }
            }
        }
        pause(Duration::from_millis(5));
    }
    Err("the run did not end".to_owned())
}

fn at(root: &Path, rel: &str) -> Result<Path, String> {
    Path::parse(&format!("{root}/{rel}")).map_err(|e| format!("{rel}: {e}"))
}

fn query(
    root: &Path,
    text: &str,
    look_in: LookIn,
    limit: usize,
    hidden: bool,
) -> Result<Query, String> {
    Query::new(text, root.clone(), look_in, limit, hidden).map_err(|e| e.to_string())
}

fn names(root: &Path, out: &Outcome) -> Vec<String> {
    let prefix = format!("{root}/");
    let mut v: Vec<String> = out
        .hits
        .iter()
        .map(|h| h.path.to_string().trim_start_matches(&prefix).to_owned())
        .collect();
    v.sort();
    v
}

fn expect(what: &str, got: Vec<String>, want: &[&str]) -> Result<(), String> {
    let want: Vec<String> = want.iter().map(|s| (*s).to_owned()).collect();
    if got == want {
        Ok(())
    } else {
        Err(format!("{what}: got {got:?}, wanted {want:?}"))
    }
}

/// FL8: every folder in `folders` (relative to `root`, with `""` for the root) is covered or
/// under a place not covered.
fn accounted(root: &Path, end: &End, folders: &[&str]) -> Result<(), String> {
    for f in folders {
        let p = if f.is_empty() {
            root.clone()
        } else {
            at(root, f)?
        };
        if !end.accounts_for(&p) {
            return Err(format!(
                "FL8: {p} is neither covered nor under a place not covered: {end:?}"
            ));
        }
    }
    Ok(())
}

const TREE: &[Item] = &[
    Item::Folder("docs"),
    Item::Folder("docs/old"),
    Item::Folder("empty"),
    Item::Folder("src"),
    Item::File(
        "docs/Report-2027.txt",
        "Quarterly numbers\nthe BUDGET is tight\nend\n",
    ),
    Item::File("docs/old/notes.txt", "nothing here\nbudget again\n"),
    Item::File("src/main.rs", "fn main() {}\n// report on budget\n"),
    Item::File("budget.md", "# Budget\n"),
    Item::File("logo.bin", "bud\u{0}get binary"),
];

const FOLDERS: &[&str] = &["", "docs", "docs/old", "empty", "src"];

const IGNORING: &[Item] = &[
    Item::File(".gitignore", "build/\n*.log\n!keep.log\n/secret.txt\n"),
    Item::Folder("build"),
    Item::Folder("src"),
    Item::Folder(".hidden"),
    Item::Folder(".git"),
    Item::File("build/target.txt", "needle"),
    Item::File("src/a.log", "needle"),
    Item::File("src/keep.log", "needle"),
    Item::File("src/b.txt", "needle"),
    Item::File("secret.txt", "needle"),
    Item::File("src/secret.txt", "needle"),
    Item::File(".hidden/h.txt", "needle"),
    Item::File(".git/config", "needle"),
];

/// Runs every check on a fresh implementation each. `pause` waits (an adapter answers on its own
/// thread).
pub fn search<S, B, P>(build: B, pause: P) -> Result<(), String>
where
    S: Search,
    B: Fn(&[Item]) -> (S, Path),
    P: Fn(Duration),
{
    names_and_contents(&build, &pause)?;
    one_hit_per_path(&build, &pause)?;
    the_limit(&build, &pause)?;
    hidden_and_ignored(&build, &pause)?;
    cancelling(&build, &pause)?;
    a_new_query_cancels(&build, &pause)?;
    absent_folder(&build, &pause)?;
    Ok(())
}

fn names_and_contents<S: Search, B: Fn(&[Item]) -> (S, Path), P: Fn(Duration)>(
    build: &B,
    pause: &P,
) -> Result<(), String> {
    let (s, root) = build(TREE);
    let run = s.search(query(&root, "REPORT", LookIn::Names, 50, false)?);
    let out = collect(&run, pause)?;
    expect("names", names(&root, &out), &["docs/Report-2027.txt"])?;
    match out.hits.first().map(|h| &h.matched) {
        Some(Matched::Name { span }) if *span == (0..6) => {}
        other => return Err(format!("the name span: {other:?}")),
    }
    if out.end.stop != Stop::Finished {
        return Err(format!("stop: {:?}", out.end.stop));
    }
    accounted(&root, &out.end, FOLDERS)?;

    let run = s.search(query(&root, "budget", LookIn::Contents, 50, false)?);
    let out = collect(&run, pause)?;
    expect(
        "contents",
        names(&root, &out),
        &[
            "budget.md",
            "docs/Report-2027.txt",
            "docs/old/notes.txt",
            "src/main.rs",
        ],
    )?;
    let line = out
        .hits
        .iter()
        .find(|h| h.path.to_string().ends_with("Report-2027.txt"))
        .map(|h| &h.matched);
    match line {
        Some(Matched::Line {
            number: 2,
            text,
            span,
        }) if text == "the BUDGET is tight" && *span == (4..10) => {}
        other => return Err(format!("the line hit: {other:?}")),
    }
    accounted(&root, &out.end, FOLDERS)?;
    if out.end.index == IndexUse::Answered
        && out.end.covered.is_empty()
        && out.end.not_covered.is_empty()
    {
        return Err("an index answer that says nothing about places".to_owned());
    }
    Ok(())
}

fn one_hit_per_path<S: Search, B: Fn(&[Item]) -> (S, Path), P: Fn(Duration)>(
    build: &B,
    pause: &P,
) -> Result<(), String> {
    let (s, root) = build(TREE);
    let run = s.search(query(&root, "budget", LookIn::Both, 50, false)?);
    let out = collect(&run, pause)?;
    let got = names(&root, &out);
    expect(
        "both",
        got,
        &[
            "budget.md",
            "docs/Report-2027.txt",
            "docs/old/notes.txt",
            "src/main.rs",
        ],
    )?;
    let by_name = out
        .hits
        .iter()
        .find(|h| h.path.to_string().ends_with("budget.md"))
        .map(|h| matches!(h.matched, Matched::Name { .. }));
    if by_name != Some(true) {
        return Err("a file found by name is a name hit".to_owned());
    }
    Ok(())
}

fn the_limit<S: Search, B: Fn(&[Item]) -> (S, Path), P: Fn(Duration)>(
    build: &B,
    pause: &P,
) -> Result<(), String> {
    let (s, root) = build(TREE);
    let run = s.search(query(&root, "budget", LookIn::Contents, 2, false)?);
    let out = collect(&run, pause)?;
    if out.hits.len() != 2 {
        return Err(format!("the limit: {} hits", out.hits.len()));
    }
    if out.end.stop != Stop::LimitReached {
        return Err(format!("stop at the limit: {:?}", out.end.stop));
    }
    if !out.end.not_covered.iter().any(|n| n.why == Why::CutShort) {
        return Err(format!("a cut-short run says so: {:?}", out.end));
    }
    accounted(&root, &out.end, FOLDERS)
}

fn hidden_and_ignored<S: Search, B: Fn(&[Item]) -> (S, Path), P: Fn(Duration)>(
    build: &B,
    pause: &P,
) -> Result<(), String> {
    let (s, root) = build(IGNORING);
    let run = s.search(query(&root, "needle", LookIn::Contents, 50, false)?);
    let out = collect(&run, pause)?;
    expect(
        "ignored and hidden",
        names(&root, &out),
        &["src/b.txt", "src/keep.log", "src/secret.txt"],
    )?;
    let run = s.search(query(&root, "needle", LookIn::Contents, 50, true)?);
    let out = collect(&run, pause)?;
    expect(
        "hidden shown, .git never",
        names(&root, &out),
        &[
            ".hidden/h.txt",
            "src/b.txt",
            "src/keep.log",
            "src/secret.txt",
        ],
    )?;
    accounted(&root, &out.end, &["", "src", ".hidden"])
}

fn cancelling<S: Search, B: Fn(&[Item]) -> (S, Path), P: Fn(Duration)>(
    build: &B,
    pause: &P,
) -> Result<(), String> {
    let (s, root) = build(TREE);
    let run = s.search(query(&root, "a", LookIn::Both, 50, false)?);
    run.cancel();
    let out = collect(&run, pause)?;
    if !matches!(out.end.stop, Stop::Cancelled | Stop::Finished) {
        return Err(format!("a cancelled run ends {:?}", out.end.stop));
    }
    accounted(&root, &out.end, FOLDERS)
}

fn a_new_query_cancels<S: Search, B: Fn(&[Item]) -> (S, Path), P: Fn(Duration)>(
    build: &B,
    pause: &P,
) -> Result<(), String> {
    let (s, root) = build(TREE);
    let first = s.search(query(&root, "a", LookIn::Both, 50, false)?);
    let second = s.search(query(&root, "budget", LookIn::Names, 50, false)?);
    let one = collect(&first, pause)?;
    if !matches!(one.end.stop, Stop::Cancelled | Stop::Finished) {
        return Err(format!("the first run ends {:?}", one.end.stop));
    }
    let two = collect(&second, pause)?;
    expect("the second query", names(&root, &two), &["budget.md"])
}

fn absent_folder<S: Search, B: Fn(&[Item]) -> (S, Path), P: Fn(Duration)>(
    build: &B,
    pause: &P,
) -> Result<(), String> {
    let (s, root) = build(TREE);
    let gone = at(&root, "no/such/folder")?;
    let run = s.search(query(&gone, "x", LookIn::Both, 5, false)?);
    let out = collect(&run, pause)?;
    if !out.hits.is_empty()
        || out
            .end
            .not_covered
            .iter()
            .all(|n| n.under != gone || n.why != Why::Unreadable)
    {
        return Err(format!(
            "a folder that is not there is not covered: {:?}",
            out.end
        ));
    }
    Ok(())
}
