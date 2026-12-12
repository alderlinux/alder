use alder_view::PaletteEntry;

use crate::CommandError;

/// One thing a palette or the launcher can offer: the entry as drawn, and the extra words
/// it can be found by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// What is drawn and what the app receives when it is run.
    pub entry: PaletteEntry,
    /// Words that find it besides its title and subtitle.
    pub keywords: Vec<String>,
}

/// A source of candidates: an app's commands, the launcher's apps, settings or windows.
///
/// A provider is given its world as data when it is built (it does no I/O here), and
/// answers with the same candidates each time it is asked.
pub trait Provider {
    /// Everything this provider offers, unranked.
    fn candidates(&self) -> Result<Vec<Candidate>, CommandError>;
}

fn is_subsequence(needle: &str, hay: &str) -> bool {
    let mut chars = hay.chars();
    needle.chars().all(|n| chars.any(|h| h == n))
}

fn normal(query: &str) -> String {
    query.trim().to_lowercase()
}

fn score_normal(query: &str, c: &Candidate) -> Option<u32> {
    if query.is_empty() {
        return Some(0);
    }
    let name = c.entry.title.as_str().to_lowercase();
    let best_name = if name == query {
        Some(1000)
    } else if name.starts_with(query) {
        Some(800)
    } else if name
        .split(|ch: char| !ch.is_alphanumeric())
        .any(|w| w.starts_with(query))
    {
        Some(600)
    } else if name.contains(query) {
        Some(400)
    } else if is_subsequence(query, &name) {
        Some(100)
    } else {
        None
    };
    let secondary = c
        .keywords
        .iter()
        .map(String::as_str)
        .chain(c.entry.subtitle.as_ref().map(|s| s.as_str()))
        .any(|k| k.to_lowercase().contains(query))
        .then_some(200);
    best_name.max(secondary)
}

/// How well a candidate matches a query. Higher is better; `None` is no match; an empty
/// query matches everything equally. The query is trimmed and lower-cased here.
///
/// The rules, from the launcher's (`alder-shell-model`), best first:
///
/// | Score | The title... |
/// | --- | --- |
/// | 1000 | equals the query |
/// | 800 | starts with it |
/// | 600 | has a word that starts with it |
/// | 400 | contains it |
/// | 200 | does not, but a keyword or the subtitle contains it |
/// | 100 | contains its letters in order |
pub fn score(query: &str, candidate: &Candidate) -> Option<u32> {
    score_normal(&normal(query), candidate)
}

/// The matches for a query, best first.
///
/// This is a function (KB3): the order depends on nothing but the query and the
/// candidates, and not on the order they are given in. Ties break by lower-cased title,
/// then title, then id, so it is total as long as ids are unique.
pub fn rank<'a>(query: &str, candidates: &'a [Candidate]) -> Vec<&'a Candidate> {
    let q = normal(query);
    let mut hits: Vec<(u32, String, &Candidate)> = candidates
        .iter()
        .filter_map(|c| score_normal(&q, c).map(|s| (s, c.entry.title.as_str().to_lowercase(), c)))
        .collect();
    hits.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.entry.title.as_str().cmp(b.2.entry.title.as_str()))
            .then_with(|| a.2.entry.id.cmp(&b.2.entry.id))
    });
    hits.into_iter().map(|(_, _, c)| c).collect()
}

/// Asks every provider, ranks the union, and keeps the best `limit`.
pub fn search(
    query: &str,
    providers: &[&dyn Provider],
    limit: usize,
) -> Result<Vec<Candidate>, CommandError> {
    let mut all = Vec::new();
    for p in providers {
        all.extend(p.candidates()?);
    }
    Ok(rank(query, &all).into_iter().take(limit).cloned().collect())
}
