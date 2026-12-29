//! Home and its project from `15` and `15b`, using the same ports, reducer and sorter as any folder.
use std::error::Error;

use alder_fileops::{
    DeviceKind, DeviceSpec, Devices, FileSpec, MemFs, Mtime, Properties, Size, Trash, Tree,
    VolumeSpec, Volumes,
};
use alder_view::{Monogram, RowId, Text};
use groves_core::{fake::FakeGroves, port::Row};

use crate::{
    Command, Contents, EntryKind, Event, Item, Listing, Path, Places, State, Timestamp, UtcOffset,
    ViewMode, step,
};

const HOME: &str = "/home/test";
const RUST: &str = "/home/test/Groves/rust";
const RUST_FOLDERS: [(&str, u32, u64); 5] = [
    ("Projects", 0, 1_797_149_640_000),
    ("scratch", 23, 1_797_149_580_000),
    ("bench", 8, 1_797_149_520_000),
    ("Downloads", 2, 1_797_149_460_000),
    ("crates-cache", 0, 1_797_149_400_000),
];
const CACHE_SIZE: Size = Size::new(1_400_000_000);
const PROJECT: &str = "/home/test/Projects/alder";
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
pub fn no_folder() -> State {
    State::default()
}

/// `15q`: `Pictures/Trip 2027`, a folder with nothing in it, in the home of the sample desk.
///
/// # Errors
/// Reports invalid fixture data or a failed listing.
pub fn empty() -> Result<(State, MemFs), Box<dyn Error>> {
    let fs = builder(false, true, true)
        .folder(&format!("{HOME}/Pictures/Trip 2027"))
        .finish()?;
    let groves = sample_places(&groves())?;
    let home = Path::parse(HOME)?;
    let places = Places {
        home: Some(home.clone()),
        groves,
        volumes: fs.volumes()?,
        devices: Vec::new(),
        show_eject: true,
        network: vec![(RowId::new("nas")?, Text::new("nas · Photos"))],
        bookmarks: Vec::new(),
        trash_count: Some(u32::try_from(fs.count()?)?),
    };
    let mut state = step(no_folder(), Event::PlacesChanged(places)).0;
    for path in [
        "/home",
        HOME,
        "/home/test/Pictures",
        "/home/test/Pictures/Trip 2027",
    ] {
        let (loading, Command::List(request, path)) = step(state, Event::GoTo(Path::parse(path)?))
        else {
            return Err("fixture did not request a listing".into());
        };
        state = step(loading, Event::Listed(request, Ok(listing(&fs, &path)?))).0;
    }
    Ok((state, fs))
}

fn tree(grove_rust: bool) -> Result<MemFs, alder_fileops::BuildError> {
    builder(grove_rust, true, true).finish()
}

fn builder(grove_rust: bool, old_trash: bool, stick: bool) -> alder_fileops::MemFsBuilder {
    let mut fs = MemFs::build()
        .volume(
            "/",
            VolumeSpec::new("This laptop", Size::new(512_000_000_000)),
        )
        // The rest of the laptop, sparse. MemFs computes free space from actual sizes.
        .file(
            "/var/other",
            FileSpec::sized(Size::new(if grove_rust {
                272_099_180_448
            } else {
                281_499_180_448
            })),
        )
        .folder(&format!("{HOME}/Desktop"))
        .folder(&format!("{HOME}/Public"));
    if stick {
        fs = fs.volume(
            "/media/KINGSTON",
            VolumeSpec::new("KINGSTON", Size::new(32_000_000_000)).ejectable(),
        );
    }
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
    if grove_rust {
        for (folder, count, _) in RUST_FOLDERS {
            fs = fs.folder(&format!("{RUST}/{folder}"));
            for n in 1..=count {
                fs = fs.file(&format!("{RUST}/{folder}/item-{n}"), FileSpec::text(""));
            }
        }
        fs = fs
            .file(
                &format!("{RUST}/crates-cache/archive"),
                FileSpec::sized(CACHE_SIZE),
            )
            .file(
                &format!("{RUST}/.cargo/cache"),
                FileSpec::sized(Size::new(7_997_859_380)),
            )
            .folder(&format!("{RUST}/.rustup"));
        for n in 1..=16 {
            fs = fs.file(&format!("{RUST}/.hidden-{n}"), FileSpec::text(""));
        }
        for (name, bytes, modified) in [
            ("flamegraph.svg", 1_800_000, 1_797_149_340_000),
            ("tokenizer.rs", 6_000, 1_797_149_280_000),
            ("perf-notes.md", 2_000, 1_797_149_220_000),
            ("rust-toolchain.toml", 140, 1_797_149_160_000),
            ("build.log", 310_000, 1_797_149_100_000),
            ("hyperfine.json", 22_000, 1_797_149_040_000),
            ("ideas.txt", 480, 1_797_148_980_000),
        ] {
            fs = fs.file(
                &format!("{RUST}/{name}"),
                FileSpec::sized(Size::new(bytes)).modified(Mtime::new(modified)),
            );
        }
    } else {
        fs = fs.folder(&format!("{RUST}/src"));
    }
    for (name, ..) in GROVES {
        fs = fs.folder(&format!("{HOME}/Groves/{name}"));
    }
    for (name, bytes) in [
        ("photo.jpg", 2_100_000),
        ("budget-2027.ods", 48_000),
        ("cv-test-2026.pdf", 96_000),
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
        if old_trash {
            fs = fs.trashed(&format!("{HOME}/old-{n}"), FileSpec::text(""));
        }
    }
    fs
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
    let mut hidden = 0usize;
    for entry in fs.list(path)? {
        if location == RUST && entry.name.as_str().starts_with('.') {
            hidden = hidden.saturating_add(1);
            continue;
        }
        let mut item = Item::from(entry);
        if item.entry.kind == EntryKind::Folder {
            let count = fs.details(&path.join(&item.entry.name))?.items;
            let folders = match location.as_str() {
                PROJECT => &PROJECT_FOLDERS[..],
                RUST => &RUST_FOLDERS[..],
                _ => &[],
            };
            if let Some((_, _, millis)) = folders
                .iter()
                .find(|(name, ..)| *name == item.entry.name.as_str())
            {
                item.entry.mtime = Mtime::new(*millis);
            }
            item.starred = in_home && item.entry.name.as_str() == "Projects";
            item.contents = match (in_home, item.entry.name.as_str()) {
                (true, "Projects") => count.map(Contents::Repositories),
                (_, "Projects") if location == RUST => Some(Contents::Projects),
                (_, "crates-cache") if location == RUST => Some(Contents::Aggregate(CACHE_SIZE)),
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
        grove_notes: (hidden > 0).then(|| crate::doors::HomeNotes {
            detail: Text::new("Fedora 45, limited to 6 cores and 8 GB."),
            used: Size::new(9_400_000_000),
            hidden: Text::new(format!("{hidden} hidden (.cargo, .rustup, …)")),
        }),
        real: None,
        hidden: 0,
    })
}

/// Also return the tree so a window or test can keep navigating the fixture.
///
/// # Errors
/// Reports invalid fixture data and failures to load the initial places and listing.
pub fn home() -> Result<(State, MemFs), Box<dyn Error>> {
    home_with(&groves(), false)
}

/// The scripted service for the sample sidebar, header and handoffs.
pub fn groves() -> FakeGroves {
    let rows = GROVES.map(|(name, image, state, _)| Row {
        name: name.into(),
        image: image.into(),
        state: state.into(),
        updates: -1,
        is_default: false,
    });
    FakeGroves::new(format!("{HOME}/Groves"), &rows)
}

/// Start the sample window with its recorded availability, never a live port.
pub fn service_for(state: &State) -> FakeGroves {
    if state.places.groves.is_some() {
        groves()
    } else {
        FakeGroves::unavailable()
    }
}

/// The same folders and places as Home, but with the Groves service absent.
///
/// # Errors
/// Reports invalid fixture data or a failed listing.
pub fn home_no_groves() -> Result<(State, MemFs), Box<dyn Error>> {
    home_with(&FakeGroves::unavailable(), false)
}

/// Home with drives from the Devices port (#790): one mounted, one not, one ejected and waiting
/// to be pulled out.
///
/// # Errors
/// Reports invalid fixture data or a failed listing.
pub fn devices() -> Result<(State, MemFs), Box<dyn Error>> {
    let stick = |label: &str, total| DeviceSpec::new(label, DeviceKind::Drive, Size::new(total));
    let mut fs = builder(false, true, false)
        .device(
            stick("KINGSTON", 32_000_000_000)
                .at("/media/KINGSTON")
                .mounted(),
        )
        .device(stick("SANDISK", 64_000_000_000).at("/media/SANDISK"))
        .device(
            stick("BACKUP", 500_000_000_000)
                .at("/media/BACKUP")
                .mounted(),
        )
        .finish()?;
    let backup = fs.devices()?.last().ok_or("missing BACKUP")?.id;
    Devices::eject(&mut fs, backup)?;
    let places = Places {
        home: Some(Path::parse(HOME)?),
        groves: sample_places(&groves())?,
        volumes: fs.volumes()?,
        devices: fs.devices()?,
        show_eject: true,
        network: vec![(RowId::new("nas")?, Text::new("nas · Photos"))],
        bookmarks: Vec::new(),
        trash_count: Some(u32::try_from(fs.count()?)?),
    };
    let state = step(no_folder(), Event::PlacesChanged(places)).0;
    let state = visit(
        state,
        &fs,
        [Path::parse("/home")?, Path::parse(HOME)?],
        "Pictures",
    )?;
    Ok((state, fs))
}

/// Refresh a sample while retaining the drawing's distribution initials.
///
/// # Errors
/// Refuses an incomplete or malformed script.
pub fn sample_places(service: &FakeGroves) -> Result<Option<Vec<crate::Grove>>, Box<dyn Error>> {
    let mut groves = crate::groves::snapshot(service)?;
    // The drawing uses distro letters; real port monograms are name initials.
    if let Some(rows) = &mut groves {
        for grove in rows {
            if let Some((_, _, _, letter)) = GROVES
                .iter()
                .find(|(name, ..)| *name == grove.info.name.as_str())
            {
                grove.monogram = Monogram::new(*letter)?;
            }
        }
    }
    Ok(groves)
}

fn home_with(service: &FakeGroves, grove_rust: bool) -> Result<(State, MemFs), Box<dyn Error>> {
    let fs = tree(grove_rust)?;
    let groves = sample_places(service)?;
    let home = Path::parse(HOME)?;
    let places = Places {
        home: Some(home.clone()),
        groves,
        volumes: fs.volumes()?,
        devices: Vec::new(),
        show_eject: true,
        network: vec![(RowId::new("nas")?, Text::new("nas · Photos"))],
        bookmarks: Vec::new(),
        trash_count: Some(u32::try_from(fs.count()?)?),
    };
    let state = step(no_folder(), Event::PlacesChanged(places)).0;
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

const KINGSTON_DCIM: &str = "/media/KINGSTON/DCIM/Lisbon";
const LISBON: &str = "/home/test/Pictures/2026/Lisbon";

/// `15k`: the Trash page, drawn at 20:14 on 10 December. Seven items, as many as the drawing
/// shows: from Home, from the `rust` grove, one with five days left, two selected.
///
/// # Errors
/// Reports invalid fixture data.
pub fn trash() -> Result<(State, MemFs, crate::trash::TrashPage), Box<dyn Error>> {
    use alder_fileops::{GroveName, TrashId, TrashItem, TrashPlace};
    let (state, fs) = home_with(&groves(), false)?;
    let item = |id, path: &str, kind, bytes, deleted, place| -> Result<TrashItem, Box<dyn Error>> {
        Ok(TrashItem {
            id: TrashId::new(id),
            original: Path::parse(path)?,
            kind,
            size: Size::new(bytes),
            deleted: Mtime::new(deleted),
            place,
        })
    };
    let (file, folder) = (EntryKind::File, EntryKind::Folder);
    let items = vec![
        item(
            1,
            "/home/test/Documents/old-notes.md",
            file,
            3_000,
            1_796_886_720_000,
            TrashPlace::Computer,
        )?,
        item(
            2,
            "/home/test/Projects/draft-site",
            folder,
            212_000_000,
            1_796_884_800_000,
            TrashPlace::Computer,
        )?,
        item(
            3,
            "/home/test/Downloads/photos-old.zip",
            file,
            86_000_000,
            1_796_839_200_000,
            TrashPlace::Computer,
        )?,
        item(
            4,
            "/home/test/Groves/rust/scratch/tokenizer-old.rs",
            file,
            6_000,
            1_796_812_200_000,
            TrashPlace::Grove(GroveName::parse("rust").map_err(|e| format!("{e:?}"))?),
        )?,
        item(
            5,
            "/home/test/Pictures/Lisbon/IMG_4001.HEIC",
            file,
            2_600_000,
            1_796_739_240_000,
            TrashPlace::Computer,
        )?,
        item(
            6,
            "/home/test/Documents/Scans/scan-0412.pdf",
            file,
            1_100_000,
            1_796_393_640_000,
            TrashPlace::Computer,
        )?,
        item(
            7,
            "/home/test/Documents/budget-2026.ods",
            file,
            40_000,
            1_794_766_440_000,
            TrashPlace::Computer,
        )?,
    ];
    let setting = crate::trash::Setting {
        home: state.places.home.clone(),
        groves: state.places.groves.clone().unwrap_or_default(),
        now: Timestamp::from_millis(1_796_933_640_000),
        offset: UtcOffset::UTC,
    };
    let mut page = crate::trash::TrashPage::new(items, Default::default(), setting);
    page.select([TrashId::new(2), TrashId::new(3)]);
    let mut places = state.places.clone();
    places.trash_count = Some(u32::try_from(page.len())?);
    let state = step(state, Event::PlacesChanged(places)).0;
    Ok((state, fs, page))
}

/// `15d`: the sample window while a copy from the stick asks about one file.
pub struct CopyConflict {
    /// The folder the copy goes into, as it is part-way through.
    pub state: State,
    /// The tree, with the copy's effects so far.
    pub fs: MemFs,
    /// The job and the Trash that was undoable a moment ago.
    pub jobs: crate::jobs::Jobs,
    /// The time the views are drawn at.
    pub now: Timestamp,
    held: (crate::jobs::Job, crate::jobs::Link),
}

impl CopyConflict {
    /// Everything, so a window can show the state and the host can hold the jobs.
    pub fn into_parts(
        self,
    ) -> (
        State,
        MemFs,
        crate::jobs::Jobs,
        Timestamp,
        (crate::jobs::Job, crate::jobs::Link),
    ) {
        (self.state, self.fs, self.jobs, self.now, self.held)
    }
}

/// The `15d` sample, recorded from the job machine rather than drawn: twelve files moved to the
/// Trash two minutes ago, then a copy of the stick's photos into `Lisbon` where two names hold
/// identical files and one holds a different file. The copy has gone on past the question and
/// waits for its answer.
///
/// # Errors
/// Reports malformed fixture data or a failed run of the sample job.
pub fn copy_conflict() -> Result<CopyConflict, Box<dyn Error>> {
    use crate::jobs::{Intent, Jobs, Next, Pumped};
    use alder_fileops::job::{JobOp, Request};
    let now = Timestamp::from_millis(NOW);
    let mut b = builder(false, false, true).folder(LISBON);
    for n in 1..=12 {
        b = b.file(
            &format!("{HOME}/Downloads/scan-{n}.pdf"),
            FileSpec::text("scan"),
        );
    }
    // The stick: photos 4790 to 4838, a few of them videos, 1.3 to 3.8 GB in all.
    let mut sources = Vec::new();
    for n in 4790..=4838u32 {
        let (ext, bytes) = if n % 12 == 0 {
            ("MOV", 48_000_000)
        } else {
            (
                "HEIC",
                3_100_000_u64.saturating_add(
                    u64::from(n.checked_rem(7).unwrap_or(0)).saturating_mul(300_000),
                ),
            )
        };
        let name = format!("IMG_{n}.{ext}");
        let modified = Mtime::new(NOW - 50_000_000);
        b = b.file(
            &format!("{KINGSTON_DCIM}/{name}"),
            FileSpec::sized(Size::new(bytes)).modified(modified),
        );
        if matches!(n, 4790 | 4791) {
            // The same bytes, so the same name is the same photo.
            b = b.file(
                &format!("{LISBON}/{name}"),
                FileSpec::sized(Size::new(bytes)).modified(modified),
            );
        }
        if matches!(n, 4821 | 4833) {
            b = b.file(
                &format!("{LISBON}/{name}"),
                FileSpec::sized(Size::new(3_100_000)).modified(Mtime::new(NOW - 66_000_000)),
            );
        }
        sources.push(Path::parse(&format!("{KINGSTON_DCIM}/{name}"))?);
    }
    let mut fs = b.finish()?;
    let mut jobs = Jobs::new();
    let here = Path::parse(&format!("{HOME}/Downloads"))?;
    let trash = (1..=12)
        .map(|n| Path::parse(&format!("{HOME}/Downloads/scan-{n}.pdf")))
        .collect::<Result<Vec<_>, _>>()?;
    let Next::Start(request) = jobs.intent(Intent::Trash(trash), &here) else {
        return Err("a Trash intent starts a job".into());
    };
    let (mut job, link) = jobs
        .begin(&fs, &request, Timestamp::from_millis(NOW - 125_000))
        .map_err(|e| format!("{e:?}"))?;
    while job.pump(&mut fs, Timestamp::from_millis(NOW - 120_000)) == Pumped::Go {}
    link.publish(&job);
    jobs.poll(Timestamp::from_millis(NOW - 120_000));
    let lisbon = Path::parse(LISBON)?;
    let request = Request {
        op: JobOp::Copy,
        sources,
        destination: lisbon.clone(),
    };
    let (mut job, link) = jobs
        .begin(&fs, &request, Timestamp::from_millis(NOW - 30_000))
        .map_err(|e| format!("{e:?}"))?;
    // Up to the question, and a little past it: the others do not wait.
    let mut after = 0_u32;
    for _ in 0..400 {
        if !job.snapshot().waiting.is_empty() {
            after = after.saturating_add(1);
            if after > 24 {
                break;
            }
        }
        if job.pump(&mut fs, now) != Pumped::Go {
            break;
        }
    }
    link.publish(&job);
    let groves = sample_places(&groves())?;
    let home = Path::parse(HOME)?;
    let places = Places {
        home: Some(home.clone()),
        groves,
        volumes: fs.volumes()?,
        devices: Vec::new(),
        show_eject: true,
        network: vec![(RowId::new("nas")?, Text::new("nas · Photos"))],
        bookmarks: Vec::new(),
        trash_count: Some(u32::try_from(fs.count()?)?),
    };
    let state = step(no_folder(), Event::PlacesChanged(places)).0;
    let state = visit(
        state,
        &fs,
        [
            Path::parse("/home")?,
            home.clone(),
            home.join(&alder_fileops::Name::new("Pictures")?),
            Path::parse("/home/test/Pictures/2026")?,
            lisbon,
        ],
        "IMG_4790.HEIC",
    )?;
    Ok(CopyConflict {
        state,
        fs,
        jobs,
        now,
        held: (job, link),
    })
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

/// One file of every family `crate::art` knows, in a folder of its own, as a grid or a list.
///
/// # Errors
/// Reports invalid sample data or a failed listing.
pub fn kinds(mode: ViewMode) -> Result<(State, MemFs), Box<dyn Error>> {
    let (state, _) = home()?;
    let folder = format!("{HOME}/Kinds");
    let mut fs = MemFs::build().volume(
        "/",
        VolumeSpec::new("This laptop", Size::new(512_000_000_000)),
    );
    for (name, bytes) in [
        ("notes.txt", 1_000),
        ("README.md", 8_400),
        ("tokenizer.rs", 6_000),
        ("hyperfine.json", 22_000),
        ("Cargo.lock", 96_000),
        ("LICENSE", 35_000),
        ("tax-return.pdf", 412_000),
        ("photo.jpg", 2_100_000),
        ("tram-28.flac", 31_000_000),
        ("tram-28.mov", 212_000_000),
        ("fonts-backup.zip", 86_000_000),
        ("budget-2027.ods", 48_000),
        ("build.log", 310_000),
        ("firmware.bin", 512_000),
    ] {
        fs = fs.file(
            &format!("{folder}/{name}"),
            FileSpec::sized(Size::new(bytes)).modified(Mtime::new(1_797_148_920_000)),
        );
    }
    let fs = fs.finish()?;
    let state = visit(state, &fs, [Path::parse(&folder)?], "README.md")?;
    Ok((step(state, Event::ViewChanged(mode)).0, fs))
}

/// The `15c` sample, visited through the Groves folder.
///
/// # Errors
/// Reports invalid sample data or an unreadable listing.
pub fn grove_rust() -> Result<(State, MemFs), Box<dyn Error>> {
    let (state, fs) = home_with(&groves(), true)?;
    let state = visit(
        state,
        &fs,
        [Path::parse(&format!("{HOME}/Groves"))?, Path::parse(RUST)?],
        "scratch",
    )?;
    let sort = crate::Sort {
        field: crate::SortField::Modified,
        descending: true,
        folders_first: true,
    };
    Ok((step(state, Event::SortChanged(sort)).0, fs))
}

/// The `15t` sample (`Pictures` with two-line rows below 640 px and Grid above 640 px).
///
/// # Errors
/// Reports invalid sample data or an unreadable listing.
pub fn narrow() -> Result<(State, MemFs), Box<dyn Error>> {
    let mut b = MemFs::build()
        .volume(
            "/",
            VolumeSpec::new("This laptop", Size::new(512_000_000_000)),
        )
        // Leaves ~212 GB free on the sample laptop volume, matching `15t-files-narrow`.
        .file("/var/other", FileSpec::sized(Size::new(300_000_000_000)))
        .volume(
            "/media/KINGSTON",
            VolumeSpec::new("KINGSTON", Size::new(32_000_000_000)).ejectable(),
        )
        .folder(&format!("{HOME}/Desktop"))
        .folder(&format!("{HOME}/Documents"))
        .folder(&format!("{HOME}/Downloads"))
        .folder(&format!("{HOME}/Projects"))
        .folder(&format!("{HOME}/Pictures"));
    for (name, ..) in GROVES {
        b = b.folder(&format!("{HOME}/Groves/{name}"));
    }
    let pictures = format!("{HOME}/Pictures");
    for (folder, count) in [("Lisbon", 214u32), ("Screenshots", 312), ("Wallpapers", 18)] {
        b = b.folder(&format!("{pictures}/{folder}"));
        for n in 1..=count {
            b = b.file(&format!("{pictures}/{folder}/item-{n}"), FileSpec::text(""));
        }
    }
    // Today, 08:11 (3 minutes before NOW = 08:14 UTC) and Yesterday, 18:20 UTC.
    let today_0811 = Mtime::new(NOW - 180_000);
    let yesterday_1820 = Mtime::new(NOW - (13 * 3_600 + 54 * 60) * 1_000);
    for (name, bytes, mtime) in [
        ("IMG_4790.HEIC", 2_400_000, today_0811),
        ("IMG_4791.HEIC", 3_100_000, today_0811),
        ("lease-renewal-2027.pdf", 214_000, yesterday_1820),
    ] {
        b = b.file(
            &format!("{pictures}/{name}"),
            FileSpec::sized(Size::new(bytes)).modified(mtime),
        );
    }
    for n in 1..=12 {
        b = b.trashed(&format!("{HOME}/old-{n}"), FileSpec::text(""));
    }
    let fs = b.finish()?;
    let groves = sample_places(&groves())?;
    let home = Path::parse(HOME)?;
    let places = Places {
        home: Some(home.clone()),
        groves,
        volumes: fs.volumes()?,
        devices: Vec::new(),
        show_eject: true,
        network: vec![(RowId::new("nas")?, Text::new("nas · Photos"))],
        bookmarks: Vec::new(),
        trash_count: Some(u32::try_from(fs.count()?)?),
    };
    let state = step(no_folder(), Event::PlacesChanged(places)).0;
    let state = visit(
        state,
        &fs,
        [Path::parse("/home")?, home, Path::parse(&pictures)?],
        "IMG_4791.HEIC",
    )?;
    Ok((state, fs))
}

/// An unknown name gives `None`.
///
/// # Errors
/// Returns the fixture's construction error rather than substituting an empty state.
pub fn named(name: &str) -> Result<Option<State>, Box<dyn Error>> {
    match name {
        "no-folder" => Ok(Some(no_folder())),
        "empty" => empty().map(|(state, _)| Some(state)),
        "home" => home().map(|(state, _)| Some(state)),
        "home-no-groves" => home_no_groves().map(|(state, _)| Some(state)),
        "grove-rust" => grove_rust().map(|(state, _)| Some(state)),
        "project" => project().map(|(state, _)| Some(state)),
        "narrow" => narrow().map(|(state, _)| Some(state)),
        "kinds" => kinds(ViewMode::Grid).map(|(state, _)| Some(state)),
        "kinds-list" => kinds(ViewMode::List).map(|(state, _)| Some(state)),
        "copy-conflict" => copy_conflict().map(|c| Some(c.state)),
        "trash" => trash().map(|(state, ..)| Some(state)),
        _ => Ok(None),
    }
}

fn project_context(path: &Path) -> Option<crate::project::Project> {
    use crate::project::{self, Change, Changes, Checkout, FakeGit, GitStatus};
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
    let apps = catalogue()?;
    let offers = project::offers(&Path::parse(HOME).ok()?, path, &apps, &[]);
    project::project(git.checkout(path)?, &offers, &apps).ok()
}

/// The installed applications of the sample desk, never the user's catalogue.
pub fn catalogue() -> Option<alder_apps::open::Snapshot> {
    use alder_apps::{open::Snapshot, parse_entry};
    Some(Snapshot {
        apps: vec![
            parse_entry(
                "dev.alderlinux.Groves",
                "[Desktop Entry]\nType=Application\nName=Groves\n",
            )?,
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
    })
}
