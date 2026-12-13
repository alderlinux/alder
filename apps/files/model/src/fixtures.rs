//! The Home of `15-files-home`, using the same ports, reducer and sorter as any folder.
use std::error::Error;

use alder_fileops::{
    FileSpec, GroveName, MemFs, Mtime, Properties, Size, Trash, Tree, VolumeSpec, Volumes,
};
use alder_view::{Dye, Monogram, RowId, Text};

use crate::{
    Command, Contents, EntryKind, Event, Grove, Item, Listing, Path, Places, State, Timestamp,
    UtcOffset, step,
};

const HOME: &str = "/home/rowan";
const GROVES: [(&str, char, Dye, bool); 4] = [
    ("work", 'U', Dye::Ochre, true),
    ("rust", 'F', Dye::Fen, true),
    ("sandbox", 'A', Dye::Slate, false),
    ("data", 'D', Dye::Clay, false),
];

/// The original scaffold with no folder open.
pub fn empty() -> State {
    State::default()
}

fn tree() -> Result<MemFs, alder_fileops::BuildError> {
    let mut fs = MemFs::build()
        .volume(
            "/",
            VolumeSpec::new("This laptop", Size::new(512_000_000_000)),
        )
        .volume(
            "/media/KINGSTON",
            VolumeSpec::new("KINGSTON", Size::new(32_000_000_000)).ejectable(),
        )
        // The rest of the laptop, sparse. MemFs computes free space from actual sizes.
        .file("/var/other", FileSpec::sized(Size::new(299_699_325_000)))
        .folder(&format!("{HOME}/Desktop"))
        .folder(&format!("{HOME}/Public"));
    for (name, count) in [
        ("Documents", 38),
        ("Downloads", 6),
        ("Music", 214),
        ("Pictures", 1206),
        ("Videos", 17),
    ] {
        for n in 1..=count {
            fs = fs.file(&format!("{HOME}/{name}/item-{n}"), FileSpec::text(""));
        }
    }
    for n in 1..=9 {
        fs = fs.folder(&format!("{HOME}/Projects/project-{n}"));
    }
    for (name, ..) in GROVES {
        fs = fs.folder(&format!("{HOME}/Groves/{name}"));
    }
    for (name, bytes) in [
        ("rowan.jpg", 2_100_000),
        ("budget-2027.ods", 48_000),
        ("cv-rowan-2026.pdf", 96_000),
        ("fonts-backup.zip", 86_000_000),
        ("keymap.svg", 18_000),
        ("tax-return-2025.pdf", 412_000),
        ("todo.txt", 1_000),
        ("tram-28.mov", 212_000_000),
    ] {
        fs = fs.file(
            &format!("{HOME}/{name}"),
            FileSpec::sized(Size::new(bytes)).modified(Mtime::new(28_920_000)),
        );
    }
    for n in 1..=12 {
        fs = fs.trashed(&format!("{HOME}/old-{n}"), FileSpec::text(""));
    }
    fs.finish()
}

/// Read folder counts from the tree. Projects' annotation is fixture data, not a
/// guess about real folders or Git.
///
/// # Errors
/// Returns the port's error if a listing or folder detail cannot be read.
pub fn listing(fs: &MemFs, path: &Path) -> Result<Listing, alder_fileops::FsError> {
    let mut entries = Vec::new();
    let in_home = path.to_string() == HOME;
    for entry in fs.list(path)? {
        let mut item = Item::from(entry);
        if item.entry.kind == EntryKind::Folder {
            let count = fs.details(&path.join(&item.entry.name))?.items;
            item.starred = in_home && item.entry.name.as_str() == "Projects";
            item.contents = match (in_home, item.entry.name.as_str()) {
                (true, "Projects") => count.map(Contents::Repositories),
                (true, "Groves") => count.map(Contents::Groves),
                _ => count.map(Contents::Items),
            };
        }
        entries.push(item);
    }
    Ok(Listing {
        entries,
        now: Timestamp::from_millis(29_640_000),
        offset: UtcOffset::UTC,
    })
}

/// Also return the tree so a window or test can keep navigating the fixture.
///
/// # Errors
/// Reports invalid fixture data and failures to load the initial places and listing.
pub fn home() -> Result<(State, MemFs), Box<dyn Error>> {
    let fs = tree()?;
    let mut groves = Vec::new();
    for (name, letter, dye, running) in GROVES {
        groves.push(Grove {
            name: GroveName::parse(name).map_err(|e| format!("invalid fixture grove: {e}"))?,
            home: Path::parse(&format!("{HOME}/Groves/{name}"))?,
            monogram: Monogram::new(letter)?,
            dye,
            running,
        });
    }
    let home = Path::parse(HOME)?;
    let places = Places {
        home: Some(home.clone()),
        groves,
        volumes: fs.volumes()?,
        network: vec![(RowId::new("nas")?, Text::new("nas · Photos"))],
        trash_count: u32::try_from(fs.count()?)?,
    };
    let mut state = step(empty(), Event::PlacesChanged(places)).0;
    for path in [Path::parse("/home")?, home] {
        let (loading, Command::List(request, path)) = step(state, Event::GoTo(path)) else {
            return Err("Home fixture did not request a listing".into());
        };
        state = step(loading, Event::Listed(request, Ok(listing(&fs, &path)?))).0;
    }
    let pictures = state
        .entries()
        .iter()
        .find(|i| i.entry.name.as_str() == "Pictures")
        .ok_or("Home fixture is missing Pictures")?
        .key();
    Ok((step(state, Event::Select(vec![pictures])).0, fs))
}

/// An unknown name gives `None`.
///
/// # Errors
/// Returns the fixture's construction error rather than substituting an empty state.
pub fn named(name: &str) -> Result<Option<State>, Box<dyn Error>> {
    match name {
        "empty" => Ok(Some(empty())),
        "home" => home().map(|(state, _)| Some(state)),
        _ => Ok(None),
    }
}
