//! Search exported rows, not a second terminal buffer. Only byte ranges and
//! physical row numbers survive a scan. Hard line breaks delimit regex subjects.
use super::Direction;
use regex::{Regex, RegexBuilder};
use std::ops::Range;

pub const MAX_ROWS: i64 = 32_768;
const MAX_LINE: usize = 32 * 1024;
const MAX_HITS: usize = 65_536;

pub struct Query {
    pub text: String,
    pub case: bool,
    pub regex: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
    Unavailable,
}

impl From<std::num::TryFromIntError> for Error {
    fn from(_: std::num::TryFromIntError) -> Self {
        Self::Limit
    }
}

/// Row addresses are absolute. `rows().start` is the scroll adjustment's origin,
/// not necessarily zero once old history has fallen out of the ring.
pub trait Scrollback {
    fn rows(&self) -> Result<Range<i64>, Error>;
    /// A trailing LF means a hard break. A soft wrap has no terminator.
    fn row(&self, row: i64) -> Result<String, Error>;
    fn revision(&self) -> u64;
    fn cell_size(&self) -> (i64, i64);
    fn columns(&self, row: i64, bytes: Range<usize>) -> Option<Range<i64>>;
}

#[derive(Debug, PartialEq, Eq)]
pub struct Span {
    pub row: i64,
    pub bytes: Range<usize>,
    pub single_byte_cells: bool,
}

#[derive(Default, Debug)]
pub struct Matches {
    pub rows: Range<i64>,
    pub hits: Vec<Vec<Span>>,
    pub current: usize,
}

impl Matches {
    pub fn navigate(&mut self, direction: Direction) {
        let Some(last) = self.hits.len().checked_sub(1) else {
            return;
        };
        self.current = match direction {
            Direction::Next if self.current >= last => 0,
            Direction::Next => self.current.saturating_add(1),
            Direction::Previous => self.current.checked_sub(1).unwrap_or(last),
        };
    }

    pub fn selected_row(&self) -> Option<i64> {
        Some(self.hits.get(self.current)?.first()?.row)
    }
}

struct Scan {
    pattern: Regex,
    matches: Matches,
    line: String,
    parts: Vec<(i64, Range<usize>, bool)>,
    budget: usize,
}

impl Scan {
    fn new(query: Query, rows: Range<i64>) -> Result<Self, Error> {
        if query.text.contains('\0') {
            return Err(Error::Invalid);
        }
        if query.text.len() > 4096 {
            return Err(Error::Limit);
        }
        let pattern = if query.regex {
            query.text
        } else {
            regex::escape(&query.text)
        };
        let pattern = RegexBuilder::new(&pattern)
            .case_insensitive(!query.case)
            .size_limit(256 * 1024)
            .dfa_size_limit(2 * 1024 * 1024)
            .build()
            .map_err(|e| {
                if matches!(e, regex::Error::CompiledTooBig(_)) {
                    Error::Limit
                } else {
                    Error::Invalid
                }
            })?;
        Ok(Self {
            pattern,
            matches: Matches {
                rows,
                ..Matches::default()
            },
            line: String::new(),
            parts: vec![],
            budget: 64 * 1024 * 1024,
        })
    }

    fn append(&mut self, row: i64, text: &str) -> Result<(), Error> {
        let body = text.strip_suffix('\n').unwrap_or(text);
        let start = self.line.len();
        if start.saturating_add(body.len()) > MAX_LINE {
            return Err(Error::Limit);
        }
        self.line.push_str(body);
        if !body.is_empty() {
            let simple = body.is_ascii() && !body.contains('\t');
            self.parts.push((row, start..self.line.len(), simple));
        }
        if body.len() == text.len() && row.saturating_add(1) < self.matches.rows.end {
            return Ok(());
        }

        // A single find is linear, but iterating over suffixes can be quadratic.
        // Charge the whole remaining subject, including zero-width advances.
        let mut previous = 0;
        for found in self.pattern.find_iter(&self.line) {
            self.budget = self
                .budget
                .checked_sub(self.line.len().saturating_sub(previous))
                .ok_or(Error::Limit)?;
            previous = found.end();
            if found.is_empty() {
                continue;
            }
            if self.matches.hits.len() >= MAX_HITS {
                return Err(Error::Limit);
            }
            let start = self
                .parts
                .partition_point(|(_, part, _)| part.end <= found.start());
            let mut spans = vec![];
            for (row, part, simple) in self
                .parts
                .iter()
                .skip(start)
                .take_while(|(_, p, _)| p.start < found.end())
            {
                spans.push(Span {
                    row: *row,
                    single_byte_cells: *simple,
                    bytes: found.start().saturating_sub(part.start)
                        ..found.end().min(part.end).saturating_sub(part.start),
                });
            }
            self.matches.hits.push(spans);
        }
        self.line.clear();
        self.parts.clear();
        Ok(())
    }
}

// A worker panic can carry the query or scrollback in its payload. Never log it.
fn worker<T>(outcome: std::thread::Result<Result<T, Error>>) -> Result<T, Error> {
    match outcome {
        Ok(result) => result,
        Err(_) => Err(Error::Unavailable),
    }
}

/// Read in bounded batches on GTK. Compilation and matching run off the UI
/// thread. Dropping the future prevents any further reads or publication.
pub async fn find(source: &dyn Scrollback, query: Query) -> Result<Matches, Error> {
    if query.text.is_empty() {
        return Ok(Matches::default());
    }
    let mut rows = source.rows()?;
    if rows.end.saturating_sub(rows.start) > MAX_ROWS {
        return Err(Error::Limit);
    }
    let bounds = rows.clone();
    let mut scan = worker(alder_ui::tasks::spawn_blocking(move || Scan::new(query, bounds)).await)?;
    let mut remaining = 16 * 1024 * 1024usize;
    while !rows.is_empty() {
        let mut batch = vec![];
        let before = remaining;
        for row in rows.by_ref().take(64) {
            let text = source.row(row)?;
            remaining = remaining.checked_sub(text.len()).ok_or(Error::Limit)?;
            batch.push((row, text));
            if before.saturating_sub(remaining) >= MAX_LINE {
                break;
            }
        }
        scan = worker(
            alder_ui::tasks::spawn_blocking(move || {
                for (row, text) in batch {
                    scan.append(row, &text)?;
                }
                Ok(scan)
            })
            .await,
        )?;
    }
    Ok(scan.matches)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_soft_wrap_keeps_the_same_matches_and_exact_physical_ranges() {
        let line = "prefix warning, warning!";
        for width in 1..=line.len() {
            let mut scan = Scan::new(
                Query {
                    text: "warning".into(),
                    case: true,
                    regex: false,
                },
                41..100,
            )
            .unwrap();
            for (row, chunk) in line.as_bytes().chunks(width).enumerate() {
                scan.append(41 + row as i64, std::str::from_utf8(chunk).unwrap())
                    .unwrap();
            }
            scan.append(80, "\n").unwrap();
            scan.append(81, "war\n").unwrap();
            scan.append(82, "ning\n").unwrap();
            assert_eq!(scan.matches.hits.len(), 2);
            for (hit, start) in scan.matches.hits.iter().zip([7, 16]) {
                let bytes = hit.iter().flat_map(|span| {
                    let base = (span.row - 41) as usize * width;
                    span.bytes.clone().map(move |offset| base + offset)
                });
                assert!(bytes.eq(start..start + "warning".len()));
            }
        }
    }
}
