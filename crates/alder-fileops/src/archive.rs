//! Compress and extract as jobs (#738): the contract Files' archive issues (#453, #825) build
//! against.
//!
//! An archive job is a *staging* followed by the job machine's own **move**:
//!
//! 1. [`Staging::extract`] or [`Staging::compress`] reads the archive (or the sources) through
//!    [`Tree`] and a [`Codec`] and, one effect per [`Staging::step`], writes the result into a
//!    hidden folder `.alder-stage-<n>` *inside the destination folder* (so on its volume). Each
//!    step reports progress and the caller may stop between any two: [`Staging::abandon`]
//!    removes what was staged. Nothing is under a final name yet.
//! 2. [`Staging::request`] is then an ordinary [`job::Request`] that moves what was staged into
//!    the destination, so a name already there is asked about in the same dialog as a copy
//!    ("Skip", "Keep both", "Replace", F2), an identical file is skipped (F3) and a move is
//!    atomic (a rename): a cancelled job leaves entries whole or absent (F12).
//! 3. [`finish`] removes what is left of the staging.
//!
//! Undo (F13) is [`Journal::record_created`](crate::journal::Journal::record_created): it
//! removes what the job created, only while it is as the job left it. An entry the job
//! replaced under a permit is not brought back, and the toast says so.
//!
//! Confinement (F11): [`confine`] is the one function that turns an archive's member list into
//! what may be written. A member whose path is absolute, has a `..` segment, is a link, needs a
//! password, repeats a file, or lies under something that is not a folder, is *refused* with a
//! typed [`Refusal`]; the rest is extracted. Nothing writes a path that did not come out of
//! [`confine`] as a relative list of valid [`Name`]s under the staging folder.
//!
//! The codecs (zip, tar.gz, tar.zst) are an adapter's ([`Codec`]); [`MemCodec`] is the fake.
//! Archives are held in memory, as [`Tree::read`] holds a file: [`BOUND`] says how much.

use std::collections::{BTreeMap, BTreeSet};

use crate::job::Request;
use crate::{EntryKind, FsError, Mtime, Name, Path, Tree, Volumes, WriteMode, volume_of};

/// The most an archive, or all it holds once unpacked, may weigh: 1 GiB. A larger one is
/// [`ArchiveError::TooLarge`] before anything is written.
pub const BOUND: u64 = 1 << 30;

/// The archive formats Files reads and makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Format {
    Zip,
    TarGz,
    TarZst,
}

impl Format {
    /// The file name extension a new archive of this format gets.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Zip => "zip",
            Format::TarGz => "tar.gz",
            Format::TarZst => "tar.zst",
        }
    }

    /// The format a name says (`.zip`, `.tar.gz`, `.tgz`, `.tar.zst`), ignoring case.
    pub fn of(name: &str) -> Option<Format> {
        let lower = name.to_lowercase();
        if lower.ends_with(".zip") {
            Some(Format::Zip)
        } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
            Some(Format::TarGz)
        } else if lower.ends_with(".tar.zst") {
            Some(Format::TarZst)
        } else {
            None
        }
    }
}

/// What an archive member is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberKind {
    File,
    Folder,
    /// A symbolic or hard link. Never extracted (see [`Refusal::Link`]) and never made.
    Link,
}

/// One member of an archive, as a codec reads it: its path *as written in the archive*
/// (untrusted text), what it is, its bytes and its time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub path: String,
    pub kind: MemberKind,
    pub data: Vec<u8>,
    pub mtime: Mtime,
    /// The member is encrypted; its `data` is empty.
    pub needs_password: bool,
}

impl Member {
    pub fn file(path: &str, data: &[u8]) -> Member {
        Member {
            path: path.to_owned(),
            kind: MemberKind::File,
            data: data.to_vec(),
            mtime: Mtime::new(0),
            needs_password: false,
        }
    }

    pub fn folder(path: &str) -> Member {
        Member {
            path: path.to_owned(),
            kind: MemberKind::Folder,
            data: Vec::new(),
            mtime: Mtime::new(0),
            needs_password: false,
        }
    }

    pub fn link(path: &str) -> Member {
        Member {
            path: path.to_owned(),
            kind: MemberKind::Link,
            data: Vec::new(),
            mtime: Mtime::new(0),
            needs_password: false,
        }
    }
}

/// Why an archive could not be read or made. Each has one sentence for the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArchiveError {
    /// The bytes are not an archive of the format.
    NotAnArchive,
    /// It is one, and it is damaged or cut short.
    Damaged,
    /// A kind of archive this codec does not read (a format feature, not a format).
    Unsupported,
    /// The archive, or what it holds, is over [`BOUND`].
    TooLarge,
    /// The filesystem refused.
    Fs(FsError),
}

impl std::fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ArchiveError::NotAnArchive => f.write_str("this is not an archive of that kind"),
            ArchiveError::Damaged => f.write_str("the archive is damaged or incomplete"),
            ArchiveError::Unsupported => f.write_str("Files cannot read this kind of archive"),
            ArchiveError::TooLarge => f.write_str("the archive is too large to open here"),
            ArchiveError::Fs(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ArchiveError {}

impl From<FsError> for ArchiveError {
    fn from(e: FsError) -> Self {
        ArchiveError::Fs(e)
    }
}

/// Reading and writing archives, over bytes. The real one is `alder-archive`'s; both pass
/// [`conformance::archive`](crate::conformance::archive).
pub trait Codec {
    /// Every member of the archive, in archive order, paths as written. [`ArchiveError::TooLarge`]
    /// if the members' bytes together exceed [`BOUND`] (checked as they are read, so a
    /// decompression bomb is stopped, not allocated).
    fn unpack(&self, format: Format, bytes: &[u8]) -> Result<Vec<Member>, ArchiveError>;

    /// An archive of the format holding `members` (files and folders; a link is
    /// [`ArchiveError::Unsupported`]).
    fn pack(&self, format: Format, members: &[Member]) -> Result<Vec<u8>, ArchiveError>;
}

/// Why a member is not extracted. Typed, so the app can say it by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The path is absolute.
    Absolute,
    /// The path has a `..` segment.
    ParentSegment,
    /// A symbolic or hard link: it could point out of the destination, so none is made.
    Link,
    /// The member is encrypted.
    NeedsPassword,
    /// A file with this path was already in the archive.
    Duplicate,
    /// A segment is not a valid name (a NUL byte).
    BadName,
    /// It lies under a path that is a file, or a refused link.
    UnderNonFolder,
}

impl Refusal {
    /// One sentence for the person, after the member's name.
    pub fn sentence(self) -> &'static str {
        match self {
            Refusal::Absolute => "its path starts at the root, outside the folder",
            Refusal::ParentSegment => "its path leaves the folder",
            Refusal::Link => "links are not extracted",
            Refusal::NeedsPassword => "it needs a password",
            Refusal::Duplicate => "the archive holds it twice",
            Refusal::BadName => "its name is not valid",
            Refusal::UnderNonFolder => "it lies under something that is not a folder",
        }
    }
}

/// A refused member and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub path: String,
    pub why: Refusal,
}

/// One thing to write, relative to the destination: where, and which member holds its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planned {
    pub path: Vec<Name>,
    pub folder: bool,
    /// The index in the member list; `None` for a folder made only because a file lies under it.
    pub member: Option<usize>,
}

/// Decision for one archive member under F11 confinement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfineOutcome {
    /// Refused: must not be created or written.
    Refused(Refusal),
    /// Benign no-op (`.` / `./` root entry or a folder named twice).
    Skip,
    /// Safe to write under the destination: missing parent folders to create first, then this
    /// entry's validated relative path and whether it is a folder.
    Allow {
        parents: Vec<Vec<Name>>,
        path: Vec<Name>,
        folder: bool,
    },
}

/// Incremental F11 confinement state machine shared by batch [`confine`] and streaming archive
/// extraction. Pure: tracks only relative path kinds and blocked prefixes, never file payloads.
#[derive(Clone, Debug, Default)]
pub struct Confiner {
    kinds: BTreeMap<Vec<String>, bool>, // true = folder
    blocked: BTreeSet<Vec<String>>,
}

impl Confiner {
    pub fn new() -> Self {
        Self::default()
    }

    /// Checks one archive entry in archive order and updates the confinement state.
    pub fn check(&mut self, path: &str, kind: MemberKind, needs_password: bool) -> ConfineOutcome {
        if path.starts_with('/') || path.starts_with('\\') {
            return ConfineOutcome::Refused(Refusal::Absolute);
        }
        let segments: Vec<String> = path
            .split(['/', '\\'])
            .filter(|s| !s.is_empty() && *s != ".")
            .map(str::to_owned)
            .collect();
        if segments.iter().any(|s| s == "..") {
            return ConfineOutcome::Refused(Refusal::ParentSegment);
        }
        if segments.is_empty() {
            return ConfineOutcome::Skip; // "./": the destination itself
        }
        if segments.iter().any(|s| Name::new(s).is_err()) {
            return ConfineOutcome::Refused(Refusal::BadName);
        }
        let under_bad = (1..segments.len()).any(|n| {
            let prefix = segments
                .get(..n)
                .map(<[String]>::to_vec)
                .unwrap_or_default();
            self.blocked.contains(&prefix) || self.kinds.get(&prefix) == Some(&false)
        });
        if kind == MemberKind::Link {
            self.blocked.insert(segments);
            return ConfineOutcome::Refused(Refusal::Link);
        }
        if under_bad {
            return ConfineOutcome::Refused(Refusal::UnderNonFolder);
        }
        if needs_password {
            self.blocked.insert(segments);
            return ConfineOutcome::Refused(Refusal::NeedsPassword);
        }
        let folder = kind == MemberKind::Folder;
        match self.kinds.get(&segments) {
            Some(false) => return ConfineOutcome::Refused(Refusal::Duplicate),
            Some(true) if !folder => return ConfineOutcome::Refused(Refusal::UnderNonFolder),
            Some(true) => return ConfineOutcome::Skip, // a folder named twice is one folder
            None => {}
        }
        // Parents the archive did not list are made.
        let mut parents = Vec::new();
        for n in 1..segments.len() {
            let prefix = segments
                .get(..n)
                .map(<[String]>::to_vec)
                .unwrap_or_default();
            if !self.kinds.contains_key(&prefix) {
                self.kinds.insert(prefix.clone(), true);
                parents.push(names(&prefix));
            }
        }
        self.kinds.insert(segments.clone(), folder);
        ConfineOutcome::Allow {
            parents,
            path: names(&segments),
            folder,
        }
    }
}

/// F11: what may be written from a member list, and what is refused. Folders come before what
/// is in them, and every path is a relative list of valid names with no `..`.
pub fn confine(members: &[Member]) -> (Vec<Planned>, Vec<Refused>) {
    let mut confiner = Confiner::new();
    let mut planned: Vec<Planned> = Vec::new();
    let mut refused: Vec<Refused> = Vec::new();
    for (index, member) in members.iter().enumerate() {
        match confiner.check(&member.path, member.kind, member.needs_password) {
            ConfineOutcome::Refused(why) => refused.push(Refused {
                path: member.path.clone(),
                why,
            }),
            ConfineOutcome::Skip => {}
            ConfineOutcome::Allow {
                parents,
                path,
                folder,
            } => {
                for parent in parents {
                    planned.push(Planned {
                        path: parent,
                        folder: true,
                        member: None,
                    });
                }
                planned.push(Planned {
                    path,
                    folder,
                    member: Some(index),
                });
            }
        }
    }
    (planned, refused)
}

fn names(segments: &[String]) -> Vec<Name> {
    segments.iter().filter_map(|s| Name::new(s).ok()).collect()
}

/// What a staging is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Extract,
    Compress,
}

/// How far a staging is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Staged {
    pub done: usize,
    pub total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

/// What [`Staging::step`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// One more effect; there are more.
    More(Staged),
    /// Everything is staged: the caller now runs [`Staging::request`].
    Done(Staged),
}

#[derive(Clone, Debug)]
enum Work {
    Folder(Path),
    File(Path, Vec<u8>),
    /// Compress: read this path into the member list.
    Gather {
        path: Path,
        member: String,
        folder: bool,
    },
    /// Compress: pack the members and write the archive.
    Pack(Path),
}

/// The first half of an archive job. See the module documentation.
#[derive(Debug)]
pub struct Staging {
    kind: Kind,
    stage: Path,
    destination: Path,
    tops: Vec<Path>,
    work: Vec<Work>,
    next: usize,
    format: Format,
    members: Vec<Member>,
    created: Vec<Path>,
    refused: Vec<Refused>,
    bytes_done: u64,
    bytes_total: u64,
}

fn stage_name(id: u64) -> Option<Name> {
    Name::new(&format!(".alder-stage-{id}")).ok()
}

impl Staging {
    /// Extract `archive` into `destination`. Reads and unpacks the archive now and refuses
    /// (changing nothing) if it is not one, is over [`BOUND`], or if the destination's volume
    /// has less free space than the unpacked bytes need.
    pub fn extract<F: Tree + Volumes, C: Codec>(
        fs: &F,
        codec: &C,
        archive: &Path,
        destination: &Path,
        id: u64,
    ) -> Result<Staging, ArchiveError> {
        let format = archive
            .name()
            .and_then(|n| Format::of(n.as_str()))
            .ok_or(ArchiveError::NotAnArchive)?;
        let entry = fs.stat(archive)?;
        if entry.size.bytes() > BOUND {
            return Err(ArchiveError::TooLarge);
        }
        let bytes = fs.read(archive)?;
        let mut members = codec.unpack(format, &bytes)?;
        drop(bytes);
        let (planned, refused) = confine(&members);
        let stage = destination.join(&stage_name(id).ok_or(ArchiveError::Fs(FsError::Io))?);
        let mut work = vec![Work::Folder(stage.clone())];
        let mut tops: BTreeSet<Path> = BTreeSet::new();
        let mut bytes_total: u64 = 0;
        for p in &planned {
            let mut at = stage.clone();
            for n in &p.path {
                at = at.join(n);
            }
            if p.path.len() == 1 {
                tops.insert(at.clone());
            }
            match (p.folder, p.member) {
                (false, Some(i)) => {
                    let data = members
                        .get_mut(i)
                        .map(|m| std::mem::take(&mut m.data))
                        .unwrap_or_default();
                    bytes_total =
                        bytes_total.saturating_add(u64::try_from(data.len()).unwrap_or(u64::MAX));
                    work.push(Work::File(at, data));
                }
                _ => work.push(Work::Folder(at)),
            }
        }
        let volumes = fs.volumes()?;
        if volume_of(&volumes, destination).is_some_and(|v| v.free.bytes() < bytes_total) {
            return Err(ArchiveError::Fs(FsError::NoSpace(destination.clone())));
        }
        Ok(Staging {
            kind: Kind::Extract,
            stage,
            destination: destination.clone(),
            tops: tops.into_iter().collect(),
            work,
            next: 0,
            format,
            members: Vec::new(),
            created: Vec::new(),
            refused,
            bytes_done: 0,
            bytes_total,
        })
    }

    /// Compress `sources` into an archive named `name` in `destination`. Links among the
    /// sources are left out and listed in [`Staging::refused`]. Nothing is changed until the
    /// first [`Staging::step`].
    pub fn compress<F: Tree + Volumes>(
        fs: &F,
        sources: &[Path],
        destination: &Path,
        name: &Name,
        format: Format,
        id: u64,
    ) -> Result<Staging, ArchiveError> {
        let stage = destination.join(&stage_name(id).ok_or(ArchiveError::Fs(FsError::Io))?);
        let mut work = vec![Work::Folder(stage.clone())];
        let mut refused = Vec::new();
        let mut bytes_total: u64 = 0;
        for source in sources {
            let Some(top) = source.name() else {
                return Err(ArchiveError::Fs(FsError::IsRoot));
            };
            gather(
                fs,
                source,
                top.as_str(),
                &mut work,
                &mut refused,
                &mut bytes_total,
            )?;
        }
        if bytes_total > BOUND {
            return Err(ArchiveError::TooLarge);
        }
        let archive = stage.join(name);
        work.push(Work::Pack(archive.clone()));
        let volumes = fs.volumes()?;
        if volume_of(&volumes, destination).is_some_and(|v| v.free.bytes() < bytes_total) {
            return Err(ArchiveError::Fs(FsError::NoSpace(destination.clone())));
        }
        Ok(Staging {
            kind: Kind::Compress,
            stage,
            destination: destination.clone(),
            tops: vec![archive],
            work,
            next: 0,
            format,
            members: Vec::new(),
            created: Vec::new(),
            refused,
            bytes_done: 0,
            bytes_total,
        })
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// What was left out or refused, so the app can name each. Final once the staging is
    /// built (extract) or done (compress).
    pub fn refused(&self) -> &[Refused] {
        &self.refused
    }

    /// The hidden folder the work is staged in.
    pub fn stage(&self) -> &Path {
        &self.stage
    }

    fn staged(&self) -> Staged {
        Staged {
            done: self.next,
            total: self.work.len(),
            bytes_done: self.bytes_done,
            bytes_total: self.bytes_total,
        }
    }

    /// Does the next effect. A failure leaves the staging as it was after the last success;
    /// the caller then calls [`Staging::abandon`]. Between two calls the caller may cancel.
    pub fn step<F: Tree>(&mut self, fs: &mut F, codec: &impl Codec) -> Result<Step, ArchiveError> {
        let Some(work) = self.work.get(self.next).cloned() else {
            return Ok(Step::Done(self.staged()));
        };
        match work {
            Work::Folder(path) => {
                fs.create_folder(&path)?;
                self.created.push(path);
            }
            Work::File(path, data) => {
                fs.write(&path, &data, WriteMode::CreateNew)?;
                self.created.push(path);
                self.bytes_done = self
                    .bytes_done
                    .saturating_add(u64::try_from(data.len()).unwrap_or(u64::MAX));
            }
            Work::Gather {
                path,
                member,
                folder,
            } => {
                let entry = fs.stat(&path)?;
                if folder {
                    self.members.push(Member::folder(&member));
                } else {
                    let data = fs.read(&path)?;
                    self.bytes_done = self
                        .bytes_done
                        .saturating_add(u64::try_from(data.len()).unwrap_or(u64::MAX));
                    self.members.push(Member {
                        path: member,
                        kind: MemberKind::File,
                        data,
                        mtime: entry.mtime,
                        needs_password: false,
                    });
                }
            }
            Work::Pack(archive) => {
                let bytes = codec.pack(self.format, &self.members)?;
                self.members.clear();
                if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > BOUND {
                    return Err(ArchiveError::TooLarge);
                }
                fs.write(&archive, &bytes, WriteMode::CreateNew)?;
                self.created.push(archive);
            }
        }
        self.next = self.next.saturating_add(1);
        if self.next >= self.work.len() {
            Ok(Step::Done(self.staged()))
        } else {
            Ok(Step::More(self.staged()))
        }
    }

    /// The job machine's request that puts what was staged into the destination: a move, so
    /// conflicts are asked, identical files skipped and each entry arrives whole or not at all.
    /// Call it when [`Staging::step`] said [`Step::Done`].
    pub fn request(&self) -> Request {
        Request {
            op: crate::job::JobOp::Move,
            sources: self.tops.clone(),
            destination: self.destination.clone(),
        }
    }

    /// Cancel, or failure: removes everything staged so far. Nothing outside the staging
    /// folder was touched, so this leaves the destination as it was.
    pub fn abandon<F: Tree>(self, fs: &mut F) -> Result<(), FsError> {
        finish(fs, &self.stage)
    }
}

fn gather<F: Tree>(
    fs: &F,
    at: &Path,
    member: &str,
    work: &mut Vec<Work>,
    refused: &mut Vec<Refused>,
    bytes: &mut u64,
) -> Result<(), ArchiveError> {
    let entry = fs.stat(at)?;
    match entry.kind {
        EntryKind::File => {
            *bytes = bytes.saturating_add(entry.size.bytes());
            work.push(Work::Gather {
                path: at.clone(),
                member: member.to_owned(),
                folder: false,
            });
        }
        EntryKind::Folder => {
            work.push(Work::Gather {
                path: at.clone(),
                member: member.to_owned(),
                folder: true,
            });
            for child in fs.list(at)? {
                gather(
                    fs,
                    &at.join(&child.name),
                    &format!("{member}/{}", child.name),
                    work,
                    refused,
                    bytes,
                )?;
            }
        }
        EntryKind::Link => refused.push(Refused {
            path: member.to_owned(),
            why: Refusal::Link,
        }),
    }
    Ok(())
}

/// Removes a staging folder and what is left in it. Safe to call when it is gone.
pub fn finish<F: Tree>(fs: &mut F, stage: &Path) -> Result<(), FsError> {
    match fs.stat(stage) {
        Ok(_) => {}
        Err(FsError::NotFound(_)) => return Ok(()),
        Err(e) => return Err(e),
    }
    remove_tree(fs, stage)
}

fn remove_tree<F: Tree>(fs: &mut F, path: &Path) -> Result<(), FsError> {
    if fs.stat(path)?.kind == EntryKind::Folder {
        for child in fs.list(path)? {
            remove_tree(fs, &path.join(&child.name))?;
        }
    }
    fs.remove(path)
}

/// The ring while staging: "Extracting 12 items" and how far, by bytes.
pub fn progress_view(
    kind: Kind,
    staged: &Staged,
) -> Result<alder_view::Progress, alder_view::ViewError> {
    let verb = match kind {
        Kind::Extract => "Extracting",
        Kind::Compress => "Compressing",
    };
    let fraction = if staged.bytes_total > 0 {
        alder_view::Permille::of(staged.bytes_done, staged.bytes_total)
    } else {
        alder_view::Permille::of(
            u64::try_from(staged.done).unwrap_or(u64::MAX),
            u64::try_from(staged.total).unwrap_or(u64::MAX),
        )
    };
    Ok(alder_view::Progress {
        label: alder_view::Label::new(format!("{verb} {} items", staged.total))?,
        state: match fraction {
            Some(f) => alder_view::ProgressState::Running(f),
            None => alder_view::ProgressState::Indeterminate,
        },
        detail: Some(alder_view::Text::new(format!(
            "{} of {}",
            staged.done, staged.total
        ))),
    })
}

/// The fake codec: an archive is the members in a plain, line-free binary framing. It reads
/// what it wrote, for every [`Format`], and nothing else.
#[derive(Clone, Copy, Debug, Default)]
pub struct MemCodec;

const MAGIC: &[u8] = b"MEMARCH1";

fn tag(format: Format) -> u8 {
    match format {
        Format::Zip => 1,
        Format::TarGz => 2,
        Format::TarZst => 3,
    }
}

impl Codec for MemCodec {
    fn unpack(&self, format: Format, bytes: &[u8]) -> Result<Vec<Member>, ArchiveError> {
        let rest = bytes
            .strip_prefix(MAGIC)
            .ok_or(ArchiveError::NotAnArchive)?;
        let (&t, mut rest) = rest.split_first().ok_or(ArchiveError::Damaged)?;
        if t != tag(format) {
            return Err(ArchiveError::NotAnArchive);
        }
        let mut out = Vec::new();
        let mut total: u64 = 0;
        while !rest.is_empty() {
            let (kind, r) = rest.split_first().ok_or(ArchiveError::Damaged)?;
            let (path, r) = take(r)?;
            let (data, r) = take(r)?;
            let (&flags, r) = r.split_first().ok_or(ArchiveError::Damaged)?;
            total = total.saturating_add(u64::try_from(data.len()).unwrap_or(u64::MAX));
            if total > BOUND {
                return Err(ArchiveError::TooLarge);
            }
            out.push(Member {
                path: String::from_utf8(path.to_vec()).map_err(|_e| ArchiveError::Damaged)?,
                kind: match kind {
                    0 => MemberKind::File,
                    1 => MemberKind::Folder,
                    _ => MemberKind::Link,
                },
                data: data.to_vec(),
                mtime: Mtime::new(0),
                needs_password: flags & 1 == 1,
            });
            rest = r;
        }
        Ok(out)
    }

    fn pack(&self, format: Format, members: &[Member]) -> Result<Vec<u8>, ArchiveError> {
        if members.iter().any(|m| m.kind == MemberKind::Link) {
            return Err(ArchiveError::Unsupported);
        }
        MemCodec::forge(format, members)
    }
}

impl MemCodec {
    /// Writes any members, links and hostile paths included, as a crafted archive would hold
    /// them: for the tests of what extracting refuses. [`Codec::pack`] refuses links.
    pub fn forge(format: Format, members: &[Member]) -> Result<Vec<u8>, ArchiveError> {
        let mut out = MAGIC.to_vec();
        out.push(tag(format));
        for m in members {
            out.push(match m.kind {
                MemberKind::File => 0,
                MemberKind::Folder => 1,
                MemberKind::Link => 2,
            });
            put(&mut out, m.path.as_bytes());
            put(&mut out, &m.data);
            out.push(u8::from(m.needs_password));
        }
        Ok(out)
    }
}

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&u32::try_from(bytes.len()).unwrap_or(u32::MAX).to_le_bytes());
    out.extend_from_slice(bytes);
}

fn take(bytes: &[u8]) -> Result<(&[u8], &[u8]), ArchiveError> {
    let (len, rest) = bytes.split_at_checked(4).ok_or(ArchiveError::Damaged)?;
    let len = <[u8; 4]>::try_from(len).map_err(|_e| ArchiveError::Damaged)?;
    let len = usize::try_from(u32::from_le_bytes(len)).map_err(|_e| ArchiveError::Damaged)?;
    rest.split_at_checked(len).ok_or(ArchiveError::Damaged)
}

#[expect(unexpected_cfgs, reason = "Kani bounded verification harness")]
mod kani_proofs {
    #[cfg(kani)]
    use super::*;

    /// F11/F18: `confine` refuses every absolute path, parent traversal (`..`), and link member,
    /// and every `Planned` entry it emits has non-empty valid relative `Name` segments.
    #[cfg(kani)]
    #[kani::proof]
    #[kani::unwind(6)]
    fn f11_confine_rejects_escape_and_links() {
        let choice: u8 = kani::any();
        kani::assume(choice < 6);
        let kind_idx: u8 = kani::any();
        kani::assume(kind_idx < 3);
        let kind = match kind_idx {
            0 => MemberKind::File,
            1 => MemberKind::Folder,
            _ => MemberKind::Link,
        };
        let needs_password: bool = kani::any();
        let path = match choice {
            0 => "/etc/passwd",
            1 => "\\windows\\system",
            2 => "../escape",
            3 => "a/../escape",
            4 => "a/b",
            _ => "ok.txt",
        };
        let member = Member {
            path: path.to_owned(),
            kind,
            data: Vec::new(),
            mtime: Mtime::new(0),
            needs_password,
        };
        let (planned, refused) = confine(&[member]);

        let must_refuse = choice < 4 || kind == MemberKind::Link || needs_password;
        if must_refuse {
            assert!(planned.is_empty());
            assert_eq!(refused.len(), 1);
        } else {
            assert!(refused.is_empty());
            for p in &planned {
                assert!(!p.path.is_empty());
                for seg in &p.path {
                    assert_ne!(seg.as_str(), ".");
                    assert_ne!(seg.as_str(), "..");
                    assert!(!seg.as_str().contains('/'));
                    assert!(!seg.as_str().contains('\0'));
                }
            }
        }
    }
}
