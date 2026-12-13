//! Named states. Buffer content is fixture input for the text view, not editor state.
use super::{Caret, DocumentId, Event, File, SaveState, State, Tab, step};
use alder_fileops::{EntryId, Mtime, Path, Size, Stamp};
use alder_view::{
    Chip, Dye, IconName, Label, Lead, Monogram, Row, RowId, Section, Sidebar, Text, Tone, Trailing,
    ViewError,
};
use std::num::NonZeroU32;

/// The editor with nothing open.
pub fn empty() -> State {
    State::default()
}

/// The source of the note shown beside the preview in `17-editor`.
pub const LISBON_TEXT: &str = include_str!("lisbon.md");
/// The 32 displayed lines of `MODEL` in `design/mockups/src/editor.js`, not a complete crate.
pub const RUST_CODE_TEXT: &str = include_str!("rust-code.txt");

fn open(state: State, path: &str, location: Chip, id: EntryId, text: &str) -> Option<State> {
    let file = File {
        path: Path::parse(path).ok()?,
        location: Some(location),
    };
    let stamp = Stamp {
        id,
        size: Size::new(u64::try_from(text.len()).ok()?),
        mtime: Mtime::new(0),
        hash: None,
    };
    Some(step(state, Event::Open(file, stamp)).0)
}

/// The three tabs in `17-editor`, and the id of the buffer to seed with `LISBON_TEXT`.
pub fn lisbon() -> Option<(State, DocumentId)> {
    let mut state = empty();
    let mut note = None;
    for (name, id, text) in [
        ("Lisbon in March.md", 1, LISBON_TEXT),
        ("Groceries.md", 2, ""),
    ] {
        let location = Chip::Tag {
            icon: Some(IconName::new("notebook-pen").ok()?),
            text: Text::new("Notes"),
        };
        state = open(
            state,
            &format!("/home/example/Notes/{name}"),
            location,
            EntryId::new(id),
            text,
        )?;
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

/// `17b-editor-code-dark`: the rust grove, with the caret in `model.rs`.
pub fn rust_code() -> Option<(State, DocumentId)> {
    let (fixture, id) = rust_fixture()?;
    Some((fixture.state, id))
}

fn rust_fixture() -> Option<(Fixture, DocumentId)> {
    let location = Chip::Grove {
        monogram: Monogram::new('F').ok()?,
        dye: Dye::Slate,
        name: Text::new("rust"),
    };
    let root = "/home/example/Groves/rust/Projects/alder";
    let src = format!("{root}/crates/alder-shell-model/src");
    let state = open(
        empty(),
        &format!("{src}/model.rs"),
        location.clone(),
        EntryId::new(1),
        RUST_CODE_TEXT,
    )?;
    let model = state.current()?;
    let state = open(
        state,
        &format!("{src}/event.rs"),
        location.clone(),
        EntryId::new(2),
        "",
    )?;
    let event = state.current()?;
    let state = open(
        state,
        &format!("{root}/Cargo.toml"),
        location,
        EntryId::new(3),
        "",
    )?;
    let manifest = state.current()?;
    let state = step(state, Event::TextChanged(manifest)).0;
    let state = step(state, Event::Select(model)).0;
    let pos = Caret {
        line: NonZeroU32::new(27)?,
        column: NonZeroU32::new(77)?,
    };
    let project = Project([
        (model, "model.rs"),
        (event, "event.rs"),
        (manifest, "Cargo.toml"),
    ]);
    Some((
        Fixture {
            state: step(state, Event::Caret(model, pos)).0,
            text: RUST_CODE_TEXT,
            project: Some(project),
        },
        model,
    ))
}

/// Explicit membership of the example project, not a guess from paths or open tabs.
#[derive(Clone, Debug)]
pub struct Project([(DocumentId, &'static str); 3]);

impl Project {
    pub fn document(&self, row: &RowId) -> Option<DocumentId> {
        self.0
            .iter()
            .find(|(_, name)| *name == row.as_str())
            .map(|(id, _)| *id)
    }

    /// Closed files remain listed but cannot be reopened by the fixture.
    pub fn sidebar(&self, tabs: &[Tab]) -> Result<Option<Sidebar>, ViewError> {
        let mut selected = None;
        let mut rows = Vec::new();
        for (id, name) in self.0 {
            let tab = tabs.iter().find(|tab| tab.id == id);
            let row = RowId::new(name)?;
            if tab.is_some_and(|t| t.current) {
                selected = Some(row.clone());
            }
            rows.push(Row {
                id: row,
                lead: Lead::None,
                title: Text::new(name),
                subtitle: None,
                trailing: if tab.is_some_and(|t| t.status != SaveState::Saved) {
                    Trailing::Dot(Tone::Neutral)
                } else {
                    Trailing::None
                },
                label: Label::new(name)?,
                enabled: tab.is_some(),
            });
        }
        if selected.is_none() {
            return Ok(None);
        }
        Sidebar::new(
            Label::new("Folder")?,
            None,
            vec![Section {
                heading: Some(Text::new("alder")),
                rows,
            }],
            selected,
        )
        .map(Some)
    }
}

/// Fixture input for the current buffer and, when supplied, the Folder pane.
pub struct Fixture {
    pub state: State,
    pub text: &'static str,
    pub project: Option<Project>,
}

pub fn fixture(name: &str) -> Option<Fixture> {
    let (state, text) = match name {
        "empty" => (empty(), ""),
        "lisbon" => (lisbon()?.0, LISBON_TEXT),
        "rust-code" => return rust_fixture().map(|(fixture, _)| fixture),
        _ => return None,
    };
    Some(Fixture {
        state,
        text,
        project: None,
    })
}

/// A fixture and the initial text for its current document only.
pub fn named_with_text(name: &str) -> Option<(State, &'static str)> {
    fixture(name).map(|f| (f.state, f.text))
}

/// A fixture by name.
pub fn named(name: &str) -> Option<State> {
    named_with_text(name).map(|(state, _)| state)
}
