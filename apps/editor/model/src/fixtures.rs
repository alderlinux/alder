//! Named states. Buffer content is fixture input for the text view, not editor state.
use super::{Caret, Command, DocumentId, Event, File, SaveState, State, Tab, failed::Why, step};
use alder_apps::FakeApps;
use alder_fileops::{EntryId, FileSpec, MemFs, MemRecents, Mtime, Path, Size, Stamp};
use alder_view::{
    Chip, IconName, Label, Lead, Row, RowId, Section, Sidebar, Text, Tone, Trailing, ViewError,
};
use groves_core::{fake::FakeGroves, location::Roots, port::Groves};
use std::{collections::BTreeMap, num::NonZeroU32};

/// The editor with nothing open.
pub fn empty() -> State {
    State::default()
}

/// The source of the note shown beside the preview in `17-editor`.
pub const LISBON_TEXT: &str = include_str!("lisbon.md");
/// The 32 displayed lines of `MODEL`, followed by example source for the rest of its outline.
pub const RUST_CODE_TEXT: &str = concat!(
    include_str!("rust-code.txt"),
    include_str!("rust-code-tail.txt")
);

/// Same visible excerpt, but the rest of the example uses `selected` for the active
/// window. Only the four occurrences drawn in 17f belong to this file.
pub const FIND_TEXT: &str = concat!(include_str!("rust-code.txt"), include_str!("find-tail.txt"));

/// `17o-editor-split-dark`: left pane (`model.rs`) excerpt.
pub const SPLIT_MODEL_TEXT: &str = "\
pub struct BarModel {
    windows: BTreeMap<WindowId, Window>,
    focused: Option<WindowId>,
    pinned: Vec<AppId>,
}

impl BarModel {
    pub fn apply(&mut self, event: CompositorEvent) {
        match event {
            CompositorEvent::Opened { id, app, .. } => {
                self.windows.insert(id, Window::new(app));
            }
            CompositorEvent::Closed { id } => {
                self.windows.remove(&id);
            }
            CompositorEvent::Focused { id } => {
                self.focused = id;
            }
        }
    }
}
";

/// `17o-editor-split-dark`: right pane (`event.rs`) excerpt.
pub const SPLIT_EVENT_TEXT: &str = "\
/// What KWin tells the bar, one fact at a time.
#[derive(Debug, Clone)]
pub enum CompositorEvent {
    Opened { id: WindowId, app: AppId, title: String },
    Closed { id: WindowId },
    Focused { id: Option<WindowId> },
    Snapshot(Snapshot),
}

pub struct Snapshot {
    pub windows: Vec<(WindowId, Window)>,
    pub focused: Option<WindowId>,
}

impl Snapshot {
    /// Never trust a snapshot older than the last reset.
    pub fn is_stale(&self, reset: u64) -> bool {
        self.epoch < reset
    }
}
";

#[derive(Clone, Copy)]
pub struct Find {
    pub query: &'static str,
    pub replacement: &'static str,
    pub case_sensitive: bool,
}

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
    let (fixture, id) = rust_fixture(RUST_CODE_TEXT, None)?;
    Some((fixture.state, id))
}

/// In-memory ports for the named example only, never the desktop's catalogue.
#[derive(Clone)]
pub struct Script {
    pub roots: Roots,
    pub groves: FakeGroves,
    pub apps: FakeApps,
}

pub(crate) fn rust_ports() -> Option<Script> {
    let roots = Roots {
        home: "/home/example".into(),
        groves: "/home/example/Groves".into(),
    };
    let groves = FakeGroves::new(
        &roots.groves,
        &[groves_core::port::Row {
            name: "rust".into(),
            image: "registry.fedoraproject.org/fedora:44".into(),
            state: "running".into(),
            updates: -1,
            is_default: false,
        }],
    );
    let code = alder_apps::parse_entry(
        "org.example.Code",
        "[Desktop Entry]\nName=Code\nType=Application\nMimeType=x-scheme-handler/vscode;\n",
    )?;
    Some(Script {
        roots,
        groves,
        apps: FakeApps::with_entries(vec![code]),
    })
}

fn rust_fixture(text: &'static str, find: Option<Find>) -> Option<(Fixture, DocumentId)> {
    let script = rust_ports()?;
    let list = script.groves.list().ok()?;
    let root = "/home/example/Groves/rust/Projects/alder";
    let src = format!("{root}/crates/alder-shell-model/src");
    let add = |state, path: &str, id, text| {
        let folder = super::GroveFolder::locate(&Path::parse(path).ok()?, &script.roots)?;
        open(state, path, folder.chip(&list)?, EntryId::new(id), text)
    };
    let state = add(empty(), &format!("{src}/model.rs"), 1, text)?;
    let model = state.current()?;
    let state = add(state, &format!("{src}/event.rs"), 2, "")?;
    let event = state.current()?;
    let state = add(state, &format!("{root}/Cargo.toml"), 3, "")?;
    let manifest = state.current()?;
    let state = step(state, Event::TextChanged(manifest)).0;
    let state = step(state, Event::Select(model)).0;
    let (line, column) = if find.is_some() { (23, 26) } else { (27, 77) };
    let pos = Caret {
        line: NonZeroU32::new(line)?,
        column: NonZeroU32::new(column)?,
    };
    let project = Project([
        (model, "model.rs"),
        (event, "event.rs"),
        (manifest, "Cargo.toml"),
    ]);
    Some((
        Fixture {
            state: step(state, Event::Caret(model, pos)).0,
            text,
            extra_texts: BTreeMap::new(),
            find,
            project: Some(project),
            script: Some(script),
            quick_open: None,
            failed: None,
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

/// Fixture input for the current buffer and, when supplied, additional buffers or the Folder pane.
pub struct Fixture {
    pub state: State,
    pub text: &'static str,
    pub extra_texts: BTreeMap<DocumentId, &'static str>,
    pub project: Option<Project>,
    pub script: Option<Script>,
    pub find: Option<Find>,
    pub quick_open: Option<QuickOpen>,
    /// The current document's save failed (`17p`): why, and how many of its last lines are
    /// not in the file.
    pub failed: Option<(Why, usize)>,
}

/// `17o`: two Rust files side by side in the `rust` grove (`model.rs` focused on the left,
/// `event.rs` on the right).
pub fn split_view() -> Option<Fixture> {
    let script = rust_ports()?;
    let list = script.groves.list().ok()?;
    let root = "/home/example/Groves/rust/Projects/alder";
    let src = format!("{root}/crates/alder-shell-model/src");
    let add = |state, path: &str, id, text| {
        let folder = super::GroveFolder::locate(&Path::parse(path).ok()?, &script.roots)?;
        open(state, path, folder.chip(&list)?, EntryId::new(id), text)
    };
    let state = add(empty(), &format!("{src}/model.rs"), 1, SPLIT_MODEL_TEXT)?;
    let model = state.current()?;
    let state = add(state, &format!("{src}/event.rs"), 2, SPLIT_EVENT_TEXT)?;
    let event = state.current()?;
    let state = step(
        state,
        Event::Caret(
            event,
            Caret {
                line: NonZeroU32::new(6)?,
                column: NonZeroU32::new(1)?,
            },
        ),
    )
    .0;
    let state = step(state, Event::Select(model)).0;
    let state = step(
        state,
        Event::Caret(
            model,
            Caret {
                line: NonZeroU32::new(17)?,
                column: NonZeroU32::new(26)?,
            },
        ),
    )
    .0;
    let state = step(state, Event::SplitToggle).0;
    let mut extra_texts = BTreeMap::new();
    extra_texts.insert(event, SPLIT_EVENT_TEXT);
    Some(Fixture {
        state,
        text: SPLIT_MODEL_TEXT,
        extra_texts,
        project: None,
        script: Some(script),
        find: None,
        quick_open: None,
        failed: None,
    })
}

/// `17p`: the note is on a drive that was pulled out.
fn save_failed() -> Option<Fixture> {
    let drive = "Test stick";
    let location = Chip::Tag {
        icon: Some(IconName::new("usb").ok()?),
        text: Text::new(drive),
    };
    let mut state = open(
        empty(),
        &format!("/run/media/example/{drive}/Trips/Lisbon in March.md"),
        location,
        EntryId::new(1),
        LISBON_TEXT,
    )?;
    let note = state.current()?;
    state = open(
        state,
        "/home/example/Notes/Groceries.md",
        Chip::Tag {
            icon: Some(IconName::new("notebook-pen").ok()?),
            text: Text::new("Notes"),
        },
        EntryId::new(2),
        "",
    )?;
    state = step(state, Event::NewUntitled).0;
    let untitled = state.current()?;
    state = step(state, Event::TextChanged(untitled)).0;
    state = step(state, Event::Select(note)).0;
    state = step(state, Event::TextChanged(note)).0;
    let (state, Command::Write { request, .. }) = step(state, Event::Due(note)) else {
        return None;
    };
    let state = step(state, Event::SaveFailed(note, request)).0;
    let pos = Caret {
        line: NonZeroU32::new(20)?,
        column: NonZeroU32::new(25)?,
    };
    Some(Fixture {
        state: step(state, Event::Caret(note, pos)).0,
        text: LISBON_TEXT,
        extra_texts: BTreeMap::new(),
        project: None,
        script: None,
        find: None,
        quick_open: None,
        failed: Some((Why::DriveRemoved(drive.to_owned()), 12)),
    })
}

pub fn fixture(name: &str) -> Option<Fixture> {
    let (state, text) = match name {
        "empty" => (empty(), ""),
        "lisbon" => (lisbon()?.0, LISBON_TEXT),
        "quick-open" => return quick_open(),
        "save-failed" => return save_failed(),
        "split-view" => return split_view(),
        "rust-code" => return rust_fixture(RUST_CODE_TEXT, None).map(|(fixture, _)| fixture),
        "find-open" => {
            return rust_fixture(
                FIND_TEXT,
                Some(Find {
                    query: "focused",
                    replacement: "active",
                    case_sensitive: true,
                }),
            )
            .map(|(fixture, _)| fixture);
        }
        _ => return None,
    };
    Some(Fixture {
        state,
        text,
        extra_texts: BTreeMap::new(),
        project: None,
        script: None,
        find: None,
        quick_open: None,
        failed: None,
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

/// 17c uses the same search and recents contracts, entirely in memory.
#[derive(Clone)]
pub struct QuickOpen {
    pub fs: MemFs,
    pub recents: MemRecents,
    pub query: &'static str,
}

fn quick_open() -> Option<Fixture> {
    let mut note = fixture("lisbon")?;
    let mut script = rust_ports()?;
    let rows = ["rust", "work"].map(|name| groves_core::port::Row {
        name: name.into(),
        image: "registry.fedoraproject.org/fedora:44".into(),
        state: "running".into(),
        updates: -1,
        is_default: false,
    });
    script.groves = FakeGroves::new(&script.roots.groves, &rows);
    let settings = "/home/example/Groves/rust/.cargo/config.toml";
    let sheet = "/home/example/Notes/cargo-cheatsheet.md";
    let fs = MemFs::build()
        .folder("/home/example/Groves/work")
        .file(
            "/home/example/Groves/rust/Projects/alder/Cargo.toml",
            FileSpec::text("[workspace]\nresolver = \"3\"\n"),
        )
        .file(
            "/home/example/Groves/rust/Projects/alder/crates/alder-shell-model/Cargo.toml",
            FileSpec::text("[package]\nname = \"alder-shell-model\"\n"),
        )
        .file(
            "/home/example/Groves/rust/Projects/alder/Cargo.lock",
            FileSpec::text("version = 4\n"),
        )
        .file(settings, FileSpec::text("[build]\njobs = 4\n"))
        .file(
            sheet,
            FileSpec::text("# Cargo cheatsheet\n\nRun tests with `cargo test`.\n"),
        )
        .finish()
        .ok()?;
    // config.toml matches on its parent, not its name. It comes from Recents, not the index.
    let app = alder_domain::AppId::new("dev.alderlinux.Editor");
    let recents = MemRecents::new()
        .with(&Path::parse(sheet).ok()?, &app, Mtime::new(1))
        .with(&Path::parse(settings).ok()?, &app, Mtime::new(2));
    note.script = Some(script);
    note.quick_open = Some(QuickOpen {
        fs,
        recents,
        query: "cargo",
    });
    Some(note)
}
