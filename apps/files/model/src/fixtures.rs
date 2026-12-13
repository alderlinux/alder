//! Home and its project from `15` and `15b`, using the same ports, reducer and sorter as any folder.
use std::error::Error;

use alder_fileops::{FileSpec, MemFs, Mtime, Properties, Size, Trash, Tree, VolumeSpec, Volumes};
use alder_view::{Monogram, RowId, Text};
use groves_core::{fake::FakeGroves, port::Row};

use crate::{
    Command, Contents, EntryKind, Event, Item, Listing, Path, Places, State, Timestamp, UtcOffset,
    ViewMode, step,
};

const HOME: &str = "/home/rowan";
const PROJECT: &str = "/home/rowan/Projects/alder";
const BUILD_SIZE: Size = Size::new(18_200_000_000);
// 13 December 2026, 08:14 UTC. MemFs accepts file times, but folder times
// are additional listing metadata, just like the annotations for Projects.
const NOW: u64 = 1_797_149_640_000;
const PROJECT_FOLDERS: [(&str, u32, u64); 7] = [
    (".github", 3, 1_796_774_400_000),
    ("crates", 6, 1_797_147_600_000),
    ("design", 9, 1_797_148_920_000),
    ("docs", 31, 1_797_033_600_000),
    ("image", 12, 1_796_860_800_000),
    ("tools", 6, 1_797_144_660_000),
    ("target", 1, 1_797_149_580_000),
];
const GROVES: [(&str, &str, &str, char); 4] = [
    ("work", "ubuntu:26.04", "running", 'U'),
    ("rust", "fedora:45", "running", 'F'),
    ("sandbox", "arch:latest", "stopped", 'A'),
    ("data", "debian:13", "stopped", 'D'),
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
        .file("/var/other", FileSpec::sized(Size::new(281_499_180_448)))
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
    for n in 1..=8 {
        fs = fs.folder(&format!("{HOME}/Projects/project-{n}"));
    }
    for (folder, count, _) in PROJECT_FOLDERS {
        for n in 1..=count {
            let spec = if folder == "target" {
                FileSpec::sized(BUILD_SIZE)
            } else {
                FileSpec::text("")
            };
            fs = fs.file(&format!("{PROJECT}/{folder}/item-{n}"), spec);
        }
    }
    for (name, bytes, modified) in [
        ("Cargo.toml", 1_200, 1_797_147_600_000),
        ("Cargo.lock", 96_000, 1_797_147_600_000),
        ("README.md", 8_400, 1_797_148_920_000),
        ("CONTRIBUTING.md", 3_100, 1_795_824_000_000),
        ("LICENSE", 35_000, 1_793_577_600_000),
        ("Justfile", 640, 1_797_148_680_000),
        (".gitignore", 212, 1_793_750_400_000),
    ] {
        fs = fs.file(
            &format!("{PROJECT}/{name}"),
            FileSpec::sized(Size::new(bytes)).modified(Mtime::new(modified)),
        );
    }
    fs = fs.folder(&format!("{HOME}/Groves/rust/src"));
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
            FileSpec::sized(Size::new(bytes)).modified(Mtime::new(1_797_148_920_000)),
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
    let location = path.to_string();
    let in_home = location == HOME;
    for entry in fs.list(path)? {
        let mut item = Item::from(entry);
        if item.entry.kind == EntryKind::Folder {
            let count = fs.details(&path.join(&item.entry.name))?.items;
            if location == PROJECT
                && let Some((_, _, millis)) = PROJECT_FOLDERS
                    .iter()
                    .find(|(name, ..)| *name == item.entry.name.as_str())
            {
                item.entry.mtime = Mtime::new(*millis);
            }
            item.starred = in_home && item.entry.name.as_str() == "Projects";
            item.contents = match (in_home, item.entry.name.as_str()) {
                (true, "Projects") => count.map(Contents::Repositories),
                (_, "target") if location == PROJECT => Some(Contents::Aggregate(BUILD_SIZE)),
                _ => count.map(Contents::Items),
            };
        }
        entries.push(item);
    }
    Ok(Listing {
        entries,
        now: Timestamp::from_millis(NOW),
        offset: UtcOffset::UTC,
        project: project_context(path),
    })
}

/// Also return the tree so a window or test can keep navigating the fixture.
///
/// # Errors
/// Reports invalid fixture data and failures to load the initial places and listing.
pub fn home() -> Result<(State, MemFs), Box<dyn Error>> {
    let rows = GROVES.map(|(name, image, state, _)| Row {
        name: name.into(),
        image: image.into(),
        state: state.into(),
        updates: -1,
        is_default: false,
    });
    home_with(&FakeGroves::new(format!("{HOME}/Groves"), &rows))
}

/// The same folders and places as Home, but with the Groves service absent.
///
/// # Errors
/// Reports invalid fixture data or a failed listing.
pub fn home_no_groves() -> Result<(State, MemFs), Box<dyn Error>> {
    home_with(&FakeGroves::unavailable())
}

fn home_with(service: &FakeGroves) -> Result<(State, MemFs), Box<dyn Error>> {
    let fs = tree()?;
    let mut groves = crate::groves::snapshot(service)?;
    // The drawing uses distro letters; real port monograms are name initials.
    if let Some(rows) = &mut groves {
        if rows.len() != GROVES.len() {
            return Err("incomplete grove fixture".into());
        }
        for (grove, (_, _, _, letter)) in rows.iter_mut().zip(GROVES) {
            grove.monogram = Monogram::new(letter)?;
        }
    }
    let home = Path::parse(HOME)?;
    let places = Places {
        home: Some(home.clone()),
        groves,
        volumes: fs.volumes()?,
        show_eject: true,
        network: vec![(RowId::new("nas")?, Text::new("nas · Photos"))],
        trash_count: Some(u32::try_from(fs.count()?)?),
    };
    let state = step(empty(), Event::PlacesChanged(places)).0;
    let state = visit(state, &fs, [Path::parse("/home")?, home], "Pictures")?;
    Ok((state, fs))
}

fn visit(
    mut state: State,
    fs: &MemFs,
    paths: impl IntoIterator<Item = Path>,
    selected: &str,
) -> Result<State, Box<dyn Error>> {
    for path in paths {
        let (loading, Command::List(request, path)) = step(state, Event::GoTo(path)) else {
            return Err("fixture did not request a listing".into());
        };
        state = step(loading, Event::Listed(request, Ok(listing(fs, &path)?))).0;
    }
    let key = state
        .entries()
        .iter()
        .find(|item| item.entry.name.as_str() == selected)
        .ok_or_else(|| format!("fixture is missing {selected}"))?
        .key();
    Ok(step(state, Event::Select(vec![key])).0)
}

/// The `15b` list. Enter through Projects so Back and the path bar both work.
///
/// # Errors
/// Reports malformed fixture data or a failed listing.
pub fn project() -> Result<(State, MemFs), Box<dyn Error>> {
    let (state, fs) = home()?;
    let paths = [
        Path::parse(&format!("{HOME}/Projects"))?,
        Path::parse(PROJECT)?,
    ];
    let state = visit(state, &fs, paths, "README.md")?;
    Ok((step(state, Event::ViewChanged(ViewMode::List)).0, fs))
}

/// An unknown name gives `None`.
///
/// # Errors
/// Returns the fixture's construction error rather than substituting an empty state.
pub fn named(name: &str) -> Result<Option<State>, Box<dyn Error>> {
    match name {
        "empty" => Ok(Some(empty())),
        "home" => home().map(|(state, _)| Some(state)),
        "home-no-groves" => home_no_groves().map(|(state, _)| Some(state)),
        "project" => project().map(|(state, _)| Some(state)),
        _ => Ok(None),
    }
}

fn project_context(path: &Path) -> Option<crate::project::Project> {
    use crate::project::{self, Change, Changes, Checkout, FakeGit, GitStatus};
    use alder_apps::{open::Snapshot, parse_entry};
    let root = Path::parse(PROJECT).ok()?;
    if path != &root {
        return None;
    }
    let changes = Changes::collect(
        [
            ("crates/item-1".into(), Change::Modified),
            ("design/item-1".into(), Change::Modified),
            ("target".into(), Change::Ignored),
            ("Cargo.toml".into(), Change::Modified),
            ("README.md".into(), Change::Modified),
            ("Justfile".into(), Change::Added),
        ]
        .into(),
    )?;
    let git = FakeGit(
        [(
            root,
            Checkout {
                branch: "main".into(),
                commit: Some(Timestamp::from_millis(1_797_142_440_000)),
                ahead_behind: Some((2, 0)),
                changes: Some(changes),
            },
        )]
        .into(),
    );
    let apps = Snapshot {
        apps: vec![
            parse_entry(
                "dev.alderlinux.Terminal",
                "[Desktop Entry]\nType=Application\nName=Terminal\n",
            )?,
            parse_entry(
                "com.visualstudio.code",
                "[Desktop Entry]\nType=Application\nName=VS Code\nMimeType=x-scheme-handler/vscode;\n",
            )?,
        ],
        ..Snapshot::default()
    };
    let offers = project::offers(&Path::parse(HOME).ok()?, path, &apps, &[]);
    project::project(git.checkout(path)?, &offers).ok()
}
