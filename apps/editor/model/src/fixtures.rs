//! Named states. Buffer content is fixture input for the text view, not editor state.
use super::{Caret, DocumentId, Event, File, State, step};
use alder_fileops::{EntryId, Mtime, Path, Size, Stamp};
use alder_view::{Chip, IconName, Text};
use std::num::NonZeroU32;

/// The editor with nothing open.
pub fn empty() -> State {
    State::default()
}

/// The source of the note shown beside the preview in `17-editor`.
pub const LISBON_TEXT: &str = include_str!("lisbon.md");

/// The three tabs in `17-editor`, and the id of the buffer to seed with `LISBON_TEXT`.
pub fn lisbon() -> Option<(State, DocumentId)> {
    let mut state = empty();
    let mut note = None;
    for (name, id, bytes) in [
        ("Lisbon in March.md", 1, LISBON_TEXT.len()),
        ("Groceries.md", 2, 0),
    ] {
        let file = File {
            path: Path::parse(&format!("/home/example/Notes/{name}")).ok()?,
            location: Some(Chip::Tag {
                icon: Some(IconName::new("notebook-pen").ok()?),
                text: Text::new("Notes"),
            }),
        };
        let stamp = Stamp {
            id: EntryId::new(id),
            size: Size::new(u64::try_from(bytes).ok()?),
            mtime: Mtime::new(0),
            hash: None,
        };
        state = step(state, Event::Open(file, stamp)).0;
        note.get_or_insert(state.current()?);
    }
    let note = note?;
    state = step(state, Event::NewUntitled).0;
    let untitled = state.current()?;
    state = step(state, Event::TextChanged(untitled)).0;
    state = step(state, Event::Select(note)).0;
    let pos = Caret {
        line: NonZeroU32::new(20)?,
        column: NonZeroU32::new(25)?,
    };
    Some((step(state, Event::Caret(note, pos)).0, note))
}
/// A fixture by name.
pub fn named(name: &str) -> Option<State> {
    match name {
        "empty" => Some(empty()),
        "lisbon" => lisbon().map(|(s, _)| s),
        _ => None,
    }
}
