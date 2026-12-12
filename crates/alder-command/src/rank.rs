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

/// Anything that can be ranked: its title, the second line it may be found by, its
/// hidden keywords, and a stable key to break ties. [`Candidate`] is one; the launcher's
/// own entry type is another, so it ranks without being converted.
pub trait Ranked {
    /// The name the user reads; it carries the most weight.
    fn title(&self) -> &str;
    /// The second line, if any.
    fn detail(&self) -> Option<&str>;
    /// Words that find it besides its title and detail.
    fn keywords(&self) -> &[String];
    /// Breaks ties between equal scores and titles; unique per candidate in one call.
    fn tiebreak(&self) -> &str;
}

impl<T: Ranked + ?Sized> Ranked for &T {
    fn title(&self) -> &str {
        (**self).title()
    }
    fn detail(&self) -> Option<&str> {
        (**self).detail()
    }
    fn keywords(&self) -> &[String] {
        (**self).keywords()
    }
    fn tiebreak(&self) -> &str {
        (**self).tiebreak()
    }
}

impl Ranked for Candidate {
    fn title(&self) -> &str {
        self.entry.title.as_str()
    }
    fn detail(&self) -> Option<&str> {
        self.entry.subtitle.as_ref().map(|s| s.as_str())
    }
    fn keywords(&self) -> &[String] {
        &self.keywords
    }
    fn tiebreak(&self) -> &str {
        self.entry.id.as_str()
    }
}

fn is_subsequence(needle: &str, hay: &str) -> bool {
    let mut chars = hay.chars();
    needle.chars().all(|n| chars.any(|h| h == n))
}

fn normal(query: &str) -> String {
    query.trim().to_lowercase()
}

fn score_normal<T: Ranked>(query: &str, c: &T) -> Option<u32> {
    if query.is_empty() {
        return Some(0);
    }
    let name = c.title().to_lowercase();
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
        .keywords()
        .iter()
        .map(String::as_str)
        .chain(c.detail())
        .any(|k| k.to_lowercase().contains(query))
        .then_some(200);
    best_name.max(secondary)
}

/// How well something matches a query. Higher is better; `None` is no match; an empty
/// query matches everything equally. The query is trimmed and lower-cased here.
///
/// The rules, from the launcher's (`alder-shell-model` now calls this), best first:
///
/// | Score | The title... |
/// | --- | --- |
/// | 1000 | equals the query |
/// | 800 | starts with it |
/// | 600 | has a word that starts with it |
/// | 400 | contains it |
/// | 200 | does not, but a keyword or the detail contains it |
/// | 100 | contains its letters in order |
pub fn score<T: Ranked>(query: &str, item: &T) -> Option<u32> {
    score_normal(&normal(query), item)
}

/// The matches for a query, best first.
///
/// This is a function (KB3): the order depends on nothing but the query and the items,
/// and not on the order they are given in. Ties break by lower-cased title, then by
/// [`Ranked::tiebreak`], so it is total as long as tie-break keys are unique.
pub fn rank<'a, T: Ranked>(query: &str, items: &'a [T]) -> Vec<&'a T> {
    let q = normal(query);
    let mut hits: Vec<(u32, String, &T)> = items
        .iter()
        .filter_map(|c| score_normal(&q, c).map(|s| (s, c.title().to_lowercase(), c)))
        .collect();
    hits.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.tiebreak().cmp(b.2.tiebreak()))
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
    Ok(rank(query, &all)
        .into_iter()
        .take(limit)
        .cloned()
        .map(|mut c| {
            let ranges = marks(query, c.entry.title.as_str());
            // `marks` only returns ranges inside the title on character boundaries.
            if let Ok(m) = alder_view::Marks::new(&c.entry.title, ranges) {
                c.entry.marks = m;
            }
            c
        })
        .collect())
}

/// The byte ranges of `title` that `query` matched, merged where they touch: the whole run of an
/// exact, prefix, word-prefix or substring match, or each letter of a subsequence match. Empty for
/// an empty query or no match in the title (a keyword or subtitle hit marks nothing).
pub fn marks(query: &str, title: &str) -> Vec<(usize, usize)> {
    let q: Vec<char> = normal(query).chars().collect();
    if q.is_empty() {
        return Vec::new();
    }
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let chars: Vec<(usize, usize, char)> = title
        .char_indices()
        .map(|(at, c)| (at, at.saturating_add(c.len_utf8()), lower(c)))
        .collect();
    let window_at = |i: usize| {
        i.checked_add(q.len())
            .and_then(|end| chars.get(i..end))
            .filter(|w| w.iter().map(|(_, _, c)| *c).eq(q.iter().copied()))
    };
    let starts_word = |i: usize| match i.checked_sub(1) {
        None => true,
        Some(before) => chars
            .get(before)
            .is_some_and(|(_, _, c)| !c.is_alphanumeric()),
    };
    let found = (0..chars.len())
        .find(|i| window_at(*i).is_some() && starts_word(*i))
        .or_else(|| (0..chars.len()).find(|i| window_at(*i).is_some()))
        .and_then(window_at);
    if let (Some(a), Some(b)) = (found.and_then(<[_]>::first), found.and_then(<[_]>::last)) {
        return vec![(a.0, b.1)];
    }
    // A subsequence: each matched letter on its own, adjacent ones merged.
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut wanted = q.iter();
    let mut next = wanted.next();
    for (from, to, c) in &chars {
        if next == Some(c) {
            match out.last_mut() {
                Some(last) if last.1 == *from => last.1 = *to,
                _ => out.push((*from, *to)),
            }
            next = wanted.next();
        }
    }
    if next.is_some() { Vec::new() } else { out }
}
