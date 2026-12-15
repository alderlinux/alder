//! A checkout is optional context for a listing, never a prerequisite for it.
use std::collections::BTreeMap;

use alder_apps::open::{self, Offer, OpenLabel, PathTarget, Snapshot, Target};
use alder_config::{Area, Fallback, Key, Kind, Schema};
use alder_domain::{
    AppId, Timestamp,
    quantity::{Form, age},
};
use alder_fileops::{Name, Path};
use alder_view::{ActionId, OpenIn, Tone, ViewError};
use groves_core::port::GroveInfo;

/// Disable all Git work as well as its presentation.
pub static GIT_SHOW: Key = Key {
    path: "git.show",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "Show the project row, Git badges and ignored entries dimmed.",
    earlier: &[],
};
/// Keys in apps/files.toml.
pub static FILES: Schema = Schema::new(Area::new("apps/files"), &[GIT_SHOW]);

/// A single path's status against HEAD and the index. Never use the accent for Git.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// An existing file changed contents, metadata or type.
    Modified,
    /// Added to the index.
    Added,
    /// Present only in the working tree.
    Untracked,
    /// Removed in the index or working tree.
    Deleted,
    /// The index contains unresolved stages.
    Conflict,
    /// Excluded by the ignore rules.
    Ignored,
}

impl Change {
    /// Resolve two reports for one path, index first and worktree second.
    pub fn followed_by(self, next: Self) -> Self {
        if self == Self::Conflict
            || next == Self::Ignored
            || (self == Self::Added && next == Self::Modified)
        {
            self
        } else {
            next
        }
    }
}

/// The decoration for an immediate child of the checkout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// The path itself changed or was ignored.
    File(Change),
    /// Number of changed descendants, not including ignored paths.
    Inside(usize),
}

impl Mark {
    /// Short visual form and semantic colour, absent for ignored entries.
    pub fn badge(self) -> Option<(&'static str, Tone)> {
        match self {
            Self::File(Change::Modified) => Some(("M", Tone::Warn)),
            Self::File(Change::Added) => Some(("A", Tone::Ok)),
            Self::File(Change::Untracked) => Some(("U", Tone::Info)),
            Self::File(Change::Deleted) => Some(("D", Tone::Danger)),
            Self::File(Change::Conflict) => Some(("!", Tone::Danger)),
            Self::Inside(_) => Some(("●", Tone::Warn)),
            Self::File(Change::Ignored) => None,
        }
    }

    /// Spoken form, also used for the folder note and tooltip.
    pub fn description(self) -> String {
        match self {
            Self::Inside(n) => format!("{n} changed inside"),
            Self::File(change) => match change {
                Change::Modified => "Modified",
                Change::Added => "Added",
                Change::Untracked => "Untracked",
                Change::Deleted => "Deleted",
                Change::Conflict => "Conflict",
                Change::Ignored => "Ignored by Git",
            }
            .to_owned(),
        }
    }
}

/// Direct rows and whole-checkout counts. A staged and then edited file counts once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Decorations keyed by displayed name, independent of sort order.
    pub marks: BTreeMap<Name, Mark>,
    /// Changed paths other than additions.
    pub changed: usize,
    /// Staged additions and untracked paths.
    pub new: usize,
}

impl Changes {
    /// Collapse paths only after combining the index and worktree comparisons.
    pub fn collect(paths: BTreeMap<String, Change>) -> Option<Self> {
        let mut result = Self::default();
        for (path, change) in paths {
            let (top, child) = path
                .split_once('/')
                .map_or((path.as_str(), false), |(top, _)| (top, true));
            let name = Name::new(top).ok()?;
            if change == Change::Ignored {
                if !child {
                    result.marks.entry(name).or_insert(Mark::File(change));
                }
                continue;
            }
            if matches!(change, Change::Added | Change::Untracked) {
                result.new = result.new.checked_add(1)?;
            } else {
                result.changed = result.changed.checked_add(1)?;
            }
            let mark = if child {
                let previous = match result.marks.get(&name) {
                    Some(Mark::Inside(n)) => *n,
                    Some(Mark::File(_)) | None => 0,
                };
                Mark::Inside(previous.checked_add(1)?)
            } else {
                Mark::File(change)
            };
            result.marks.insert(name, mark);
        }
        Some(result)
    }

    /// Counts shared by the project row and footer.
    pub fn summary(&self) -> String {
        format!("{} changed, {} new", self.changed, self.new)
    }
}

/// A local checkout at the root of a listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkout {
    /// Branch name or detached HEAD description.
    pub branch: String,
    /// Time of the tip commit when available.
    pub commit: Option<Timestamp>,
    /// Counts relative to a known upstream only.
    pub ahead_behind: Option<(usize, usize)>,
    /// None means incomplete or over budget, not a clean checkout.
    pub changes: Option<Changes>,
}

impl Checkout {
    /// No partial summary for an incomplete scan.
    pub fn detail(&self, now: Timestamp) -> String {
        let Some(changes) = &self.changes else {
            return String::new();
        };
        let mut text = changes.summary();
        if let Some(commit) = self.commit {
            text.push_str(&format!(" · last commit {}", age(now, commit, Form::Prose)));
        }
        text
    }
}

/// Read-only status port; no discovery in parent folders.
pub trait GitStatus {
    /// Return None if the folder is not a readable checkout.
    fn checkout(&self, folder: &Path) -> Option<Checkout>;
}

/// Recorded checkout snapshots, never reading the filesystem.
pub struct FakeGit(pub BTreeMap<Path, Checkout>);

impl GitStatus for FakeGit {
    fn checkout(&self, folder: &Path) -> Option<Checkout> {
        self.0.get(folder).cloned()
    }
}

/// Project row and decorations from one status response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    /// Local Git information.
    pub checkout: Checkout,
    /// Shared handoffs actually offered for this folder.
    pub open_in: OpenIn,
    /// Action IDs name roles and places, not the app filling the role.
    pub apps: BTreeMap<ActionId, AppId>,
}

/// The same offers are rebuilt against a fresh catalogue on activation.
pub fn offers(home: &Path, folder: &Path, apps: &Snapshot, groves: &[GroveInfo]) -> Vec<Offer> {
    let path = PathTarget::new(
        folder.to_string().into(),
        open::EntryKind::Folder,
        &crate::groves::roots(home),
    );
    let name = path.location.grove().cloned();
    if let Some(name) = &name {
        let Some(info) = groves.iter().find(|g| &g.name == name) else {
            return Vec::new();
        };
        if !crate::doors::contains(home, folder, info) || info.home == path.path {
            // The grove's own home header already supplies these doors.
            return Vec::new();
        }
    }
    open::offers(&Target::Path(path), apps, groves)
        .into_iter()
        .filter(|offer| match &name {
            Some(name) => crate::doors::inside(offer, name),
            None => matches!(offer.label, OpenLabel::Terminal | OpenLabel::Code),
        })
        .collect()
}

/// The application behind this particular role when the offer was made.
pub fn resolved(offer: &Offer, snapshot: &Snapshot) -> Option<AppId> {
    let open::What::Role(role) = offer.what else {
        return None;
    };
    snapshot.resolve(role)
}

/// # Errors
/// Reject duplicate handoff actions.
pub fn project(
    checkout: Checkout,
    offers: &[Offer],
    snapshot: &Snapshot,
) -> Result<Project, ViewError> {
    Ok(Project {
        checkout,
        open_in: crate::doors::open_in(None, offers)?,
        apps: offers
            .iter()
            .filter_map(|offer| Some((offer.action()?.id, resolved(offer, snapshot)?)))
            .collect(),
    })
}
