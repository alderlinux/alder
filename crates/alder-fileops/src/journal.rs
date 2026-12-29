//! The undo journal (#325): what was done to the Trash, to names and to places, and the way
//! back. A Trash, a Restore from Trash (#1221), a rename and a same-device move can be undone; a
//! copy and a permanent deletion cannot, and are never recorded.
//!
//! The claim (F8 `undo_is_inverse`): applying the recorded undo to the result restores names and
//! places (and entry identities and times), and refuses with a typed [`UndoError`] when anything
//! the undo depends on has changed since: the moved or restored entry's [`Stamp`], the old place
//! being free, its folder still there, the item still in the Trash. A refused undo changes
//! nothing: every condition is checked before the first effect. It never guesses (no merging, no
//! fresh name).

use std::collections::{HashMap, HashSet};

use alder_view as view;

use crate::job::Done;
use crate::{EntryKind, FsError, Name, Path, Stamp, Trash, TrashId, Tree};

/// How many undoable actions the journal keeps.
pub const KEPT: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    /// Put an item back from the Trash.
    Restore { item: TrashId, original: Path },
    /// Move a restored entry back to the Trash, only while it is still `stamp` (#1221).
    ReTrash { path: Path, stamp: Stamp },
    /// Rename what is at `now` (which must still be `stamp`) back to `back`.
    Rename { now: Path, back: Path, stamp: Stamp },
    /// Remove what a job created: a file only while it is `stamp`, a folder only when nothing
    /// but what this action removes is in it (F13).
    Remove {
        path: Path,
        stamp: Stamp,
        folder: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum What {
    Trash,
    Restore,
    Move,
    Rename {
        from: Name,
        to: Name,
    },
    /// A batch (#824): `count` items now have their new names. The steps are the renames
    /// that were done, including any through a temporary name, last first.
    RenameMany {
        count: usize,
    },
    /// What an extract or a compress job made (#738); `replaced` entries were overwritten
    /// under a permit and are not brought back.
    Created {
        extract: bool,
        count: usize,
        replaced: usize,
    },
}

/// One undoable action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    what: What,
    steps: Vec<Step>,
}

impl Recorded {
    /// How many items it covers.
    pub fn items(&self) -> usize {
        if let What::RenameMany { count } | What::Created { count, .. } = self.what {
            count
        } else {
            self.steps.len()
        }
    }
}

/// Why an undo was refused. Nothing was changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UndoError {
    /// There is nothing to undo.
    Empty,
    /// The thing is no longer what the job left: edited, replaced or gone.
    Changed(Path),
    /// Its old place is taken.
    Occupied(Path),
    /// The folder it came from is gone.
    ParentGone(Path),
    /// The Trash no longer holds the item (emptied, or restored by hand).
    GoneFromTrash(TrashId),
    /// An effect failed part-way; what was already put back stays so, and the rest remains in
    /// the journal for another try.
    Failed(FsError),
}

impl std::fmt::Display for UndoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UndoError::Empty => f.write_str("nothing to undo"),
            UndoError::Changed(p) => write!(f, "{p} has changed since"),
            UndoError::Occupied(p) => write!(f, "{p} is taken"),
            UndoError::ParentGone(p) => write!(f, "the folder of {p} is gone"),
            UndoError::GoneFromTrash(id) => write!(f, "trash item {} is gone", id.get()),
            UndoError::Failed(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for UndoError {}

/// The most recent undoable actions, newest last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Journal {
    entries: Vec<Recorded>,
}

impl Journal {
    pub fn new() -> Journal {
        Journal::default()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The action an undo would take back.
    pub fn latest(&self) -> Option<&Recorded> {
        self.entries.last()
    }

    fn push(&mut self, recorded: Recorded) {
        if recorded.steps.is_empty() {
            return;
        }
        self.entries.push(recorded);
        let extra = self.entries.len().saturating_sub(KEPT);
        self.entries.drain(..extra);
    }

    /// Records what a finished job did: its Trash items, or its renames (a same-device move).
    /// Nothing is recorded if it did neither.
    pub fn record_job(&mut self, done: &[Done]) {
        let mut steps = Vec::new();
        let mut trash = true;
        for d in done {
            match d {
                Done::Trashed(item) => steps.push(Step::Restore {
                    item: item.id,
                    original: item.original.clone(),
                }),
                Done::Replaced { .. } | Done::MadeFolder { .. } => {}
                Done::Renamed { from, to, stamp } => {
                    trash = false;
                    steps.push(Step::Rename {
                        now: to.clone(),
                        back: from.clone(),
                        stamp: *stamp,
                    });
                }
            }
        }
        // A job is either a Trash or a move, never both.
        let mixed = done.iter().any(|d| matches!(d, Done::Trashed(_)))
            && done.iter().any(|d| matches!(d, Done::Renamed { .. }));
        if mixed {
            return;
        }
        self.push(Recorded {
            what: if trash { What::Trash } else { What::Move },
            steps,
        });
    }

    /// Records items restored from the Trash (#1221), each with the [`Stamp`] it had right after
    /// restoring, so one Undo moves them back to the Trash only while they have not changed since.
    /// Nothing is recorded if `restored` is empty.
    pub fn record_restore(&mut self, restored: &[(Path, Stamp)]) {
        let steps = restored
            .iter()
            .map(|(path, stamp)| Step::ReTrash {
                path: path.clone(),
                stamp: *stamp,
            })
            .collect();
        self.push(Recorded {
            what: What::Restore,
            steps,
        });
    }

    /// Renames one entry through the port and records it. The caller's refusal
    /// ([`FsError::Exists`], ...) is returned as is and nothing is recorded.
    pub fn rename<T: Tree>(
        &mut self,
        fs: &mut T,
        from: &Path,
        to: &Path,
    ) -> Result<Stamp, FsError> {
        let stamp = fs.rename(from, to, crate::RenameMode::NoReplace)?;
        if let (Some(a), Some(b)) = (from.name(), to.name()) {
            self.push(Recorded {
                what: What::Rename {
                    from: a.clone(),
                    to: b.clone(),
                },
                steps: vec![Step::Rename {
                    now: to.clone(),
                    back: from.clone(),
                    stamp,
                }],
            });
        }
        Ok(stamp)
    }

    /// Records what a finished archive job created (#738), so one Undo removes it and nothing
    /// else: every entry the job's renames brought in (a folder that came whole is listed
    /// entry by entry, with the stamps it has now), each removed only while it is as the job
    /// left it. Entries replaced under a permit are counted, and not brought back. Nothing is
    /// recorded if the job created nothing.
    pub fn record_created<T: Tree>(&mut self, fs: &T, extract: bool, done: &[Done]) {
        let mut found: Vec<(Path, Stamp, bool)> = Vec::new();
        let mut replaced = 0_usize;
        for d in done {
            match d {
                Done::Renamed { to, stamp, .. } => collect(fs, to, *stamp, &mut found),
                Done::Replaced { .. } => replaced = replaced.saturating_add(1),
                Done::MadeFolder { path, stamp } => found.push((path.clone(), *stamp, true)),
                Done::Trashed(_) => {}
            }
        }
        // Files first, then folders deepest first: the order they can be removed in.
        found.sort_by_key(|(path, _, folder)| (*folder, std::cmp::Reverse(path.names().len())));
        let count = found.len();
        let steps = found
            .into_iter()
            .map(|(path, stamp, folder)| Step::Remove {
                path,
                stamp,
                folder,
            })
            .collect();
        self.push(Recorded {
            what: What::Created {
                extract,
                count,
                replaced,
            },
            steps,
        });
    }

    /// Renames many entries as one undoable action (#824). Each pair is `(from, to)`; the
    /// pairs may swap or shift names (`a -> b, b -> a`; `1 -> 2, 2 -> 3`), which is done
    /// through names that are free at every step: a chain is done from its end, and a
    /// cycle goes through one temporary name, chosen by the kernel's "keep both" naming so
    /// it collides with nothing. Everything that can be refused is refused before the first
    /// effect (a source that is gone, a target that exists and is not itself being renamed,
    /// a name used twice). If an effect then fails, what was done stays done, is recorded
    /// as the action, and the error says which pair failed; the journal knows every name
    /// it left, temporary or not, so Undo puts everything back.
    ///
    /// Returns how many items now have their new name.
    pub fn rename_many<T: Tree>(
        &mut self,
        fs: &mut T,
        pairs: &[(Path, Path)],
    ) -> Result<usize, BatchError> {
        let todo: Vec<&(Path, Path)> = pairs.iter().filter(|(a, b)| a != b).collect();
        let fail = |pair: &(Path, Path), error: FsError, done: usize| BatchError {
            from: pair.0.clone(),
            to: pair.1.clone(),
            error,
            done,
        };
        let sources: HashSet<&Path> = todo.iter().map(|pair| &pair.0).collect();
        let mut targets: HashSet<&Path> = HashSet::new();
        for pair in &todo {
            if !targets.insert(&pair.1) {
                return Err(fail(pair, FsError::Exists(pair.1.clone()), 0));
            }
            if let Err(e) = fs.stat(&pair.0) {
                return Err(fail(pair, e, 0));
            }
            if !sources.contains(&pair.1) {
                match fs.stat(&pair.1) {
                    Ok(_) => return Err(fail(pair, FsError::Exists(pair.1.clone()), 0)),
                    Err(FsError::NotFound(_)) => {}
                    Err(e) => return Err(fail(pair, e, 0)),
                }
            }
        }
        // Where each pending entry is now (`at`; a temporary name in a cycle), and where it
        // is going.
        let mut pending: Vec<(Path, Path, Path)> = todo
            .iter()
            .map(|pair| (pair.0.clone(), pair.0.clone(), pair.1.clone()))
            .collect();
        let mut did: Vec<Step> = Vec::new();
        let mut finished = 0_usize;
        let mut failure: Option<BatchError> = None;
        while failure.is_none() {
            let here: HashSet<&Path> = pending.iter().map(|(at, _, _)| at).collect();
            let ready = pending.iter().position(|(_, _, to)| !here.contains(to));
            // With only cycles left, one entry steps out of the way first.
            let index = ready
                .or_else(|| pending.iter().position(|(at, from, _)| at == from))
                .unwrap_or(0);
            let Some((at, from, to)) = pending.get(index).cloned() else {
                break;
            };
            let is_final = ready.is_some();
            let target = if is_final {
                to.clone()
            } else {
                match temporary_name(fs, &at, &todo) {
                    Ok(t) => t,
                    Err(e) => {
                        failure = Some(fail(&(from, to), e, finished));
                        break;
                    }
                }
            };
            match fs.rename(&at, &target, crate::RenameMode::NoReplace) {
                Ok(stamp) => {
                    did.push(Step::Rename {
                        now: target.clone(),
                        back: at,
                        stamp,
                    });
                    if is_final {
                        pending.remove(index);
                        finished = finished.saturating_add(1);
                    } else if let Some(entry) = pending.get_mut(index) {
                        entry.0 = target;
                    }
                }
                Err(e) => failure = Some(fail(&(from, to), e, finished)),
            }
        }
        did.reverse();
        self.push(Recorded {
            what: What::RenameMany { count: finished },
            steps: did,
        });
        match failure {
            Some(e) => Err(e),
            None => Ok(finished),
        }
    }

    /// The toast that follows the latest action, with its Undo; `None` if there is nothing
    /// to undo.
    pub fn toast(&self) -> Result<Option<view::Toast>, view::ViewError> {
        let Some(latest) = self.latest() else {
            return Ok(None);
        };
        let n = latest.items();
        let items = if n == 1 {
            "1 item".to_string()
        } else {
            format!("{n} items")
        };
        let text = match &latest.what {
            What::Trash => format!("Moved {items} to Trash"),
            What::Restore => format!("Restored {items}"),
            What::Move => format!("Moved {items}"),
            What::Rename { from, to } => format!("Renamed {from} to {to}"),
            What::RenameMany { .. } => format!("Renamed {items}"),
            What::Created {
                extract, replaced, ..
            } => {
                let mut text = if *extract {
                    format!("Extracted {items}")
                } else {
                    "Made the archive".to_owned()
                };
                if *replaced > 0 {
                    text.push_str(&format!(
                        " ({replaced} replaced; Undo does not bring them back)"
                    ));
                }
                text
            }
        };
        let undo = view::Action::new(
            view::ActionId::new(ACTION_UNDO)?,
            view::Text::new("Undo"),
            view::Label::new(format!("Undo: {text}"))?,
        );
        Ok(Some(view::Toast {
            text: view::Text::new(text),
            tone: view::Tone::Neutral,
            undo: Some(undo),
        }))
    }

    /// Takes back the latest action. On a refusal nothing has changed and the action stays in
    /// the journal (except [`UndoError::Failed`], which keeps only what is left to do).
    pub fn undo<F: Tree + Trash>(&mut self, fs: &mut F) -> Result<usize, UndoError> {
        let Some(latest) = self.entries.last().cloned() else {
            return Err(UndoError::Empty);
        };
        check(fs, &latest.steps)?;
        let mut left = latest.steps.clone();
        let total = latest.items();
        while let Some(step) = left.first().cloned() {
            let result = match &step {
                Step::Restore { item, .. } => fs.restore(*item).map(|_| ()),
                Step::ReTrash { path, .. } => fs.trash(path).map(|_| ()),
                Step::Rename { now, back, .. } => fs
                    .rename(now, back, crate::RenameMode::NoReplace)
                    .map(|_| ()),
                Step::Remove { path, .. } => fs.remove(path),
            };
            match result {
                Ok(()) => {
                    left.remove(0);
                }
                Err(e) => {
                    if let Some(entry) = self.entries.last_mut() {
                        entry.steps = left;
                    }
                    return Err(UndoError::Failed(e));
                }
            }
        }
        self.entries.pop();
        Ok(total)
    }
}

/// Why a batch of renames stopped (#824): the pair that failed, why, and how many items had
/// already got their new names (they stay renamed, and Undo takes them back).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchError {
    pub from: Path,
    pub to: Path,
    pub error: FsError,
    pub done: usize,
}

impl std::fmt::Display for BatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "could not rename {} to {}: {}",
            self.from, self.to, self.error
        )
    }
}

impl std::error::Error for BatchError {}

/// Renames many entries as one undoable action: [`Journal::rename_many`].
pub fn rename_many<T: Tree>(
    fs: &mut T,
    journal: &mut Journal,
    pairs: &[(Path, Path)],
) -> Result<usize, BatchError> {
    journal.rename_many(fs, pairs)
}

/// A name next to `at` that nothing in its folder, and no name in the batch, uses.
fn temporary_name<T: Tree>(fs: &T, at: &Path, batch: &[&(Path, Path)]) -> Result<Path, FsError> {
    let (Some(parent), Some(name)) = (at.parent(), at.name()) else {
        return Err(FsError::IsRoot);
    };
    let entries = fs.list(&parent)?;
    let mut taken: Vec<alder_fileops_kernel::Name> = entries
        .iter()
        .map(|e| crate::job::kernel_name(&e.name))
        .collect();
    for (a, b) in batch {
        for p in [a, b] {
            if let (Some(n), true) = (p.name(), p.parent().as_ref() == Some(&parent)) {
                taken.push(crate::job::kernel_name(n));
            }
        }
    }
    let refs: Vec<&alder_fileops_kernel::Name> = taken.iter().collect();
    let kind = fs.stat(at)?.kind;
    let fresh = alder_fileops_kernel::fresh_name(
        &crate::job::kernel_name(name),
        kind == EntryKind::Folder,
        &refs,
    );
    let named = fresh
        .and_then(|n| String::from_utf8(n.0).ok())
        .and_then(|text| Name::new(&text).ok());
    match named {
        Some(n) => Ok(parent.join(&n)),
        None => Err(FsError::Exists(at.clone())),
    }
}

/// An entry the job created, and everything below it if it is a folder.
fn collect<T: Tree>(fs: &T, path: &Path, stamp: Stamp, out: &mut Vec<(Path, Stamp, bool)>) {
    let Ok(entry) = fs.stat(path) else {
        return;
    };
    if entry.kind == EntryKind::Folder {
        out.push((path.clone(), entry.stamp, true));
        if let Ok(children) = fs.list(path) {
            for child in children {
                collect(fs, &path.join(&child.name), child.stamp, out);
            }
        }
    } else {
        out.push((path.clone(), stamp, false));
    }
}

/// The id of the toast's Undo.
pub const ACTION_UNDO: &str = "undo";

fn free<F: Tree>(fs: &F, path: &Path) -> Result<(), UndoError> {
    match fs.stat(path) {
        Ok(_) => Err(UndoError::Occupied(path.clone())),
        Err(FsError::NotFound(_) | FsError::NotAFolder(_)) => Ok(()),
        Err(e) => Err(UndoError::Failed(e)),
    }
}

fn folder_there<F: Tree>(fs: &F, path: &Path) -> Result<(), UndoError> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    if parent.is_root() {
        return Ok(());
    }
    match fs.stat(&parent) {
        Ok(entry) if entry.kind == EntryKind::Folder => Ok(()),
        Ok(_) | Err(FsError::NotFound(_) | FsError::NotAFolder(_)) => {
            Err(UndoError::ParentGone(path.clone()))
        }
        Err(e) => Err(UndoError::Failed(e)),
    }
}

/// Every condition of every step, before the first effect.
fn check<F: Tree + Trash>(fs: &F, steps: &[Step]) -> Result<(), UndoError> {
    let items = if steps.iter().any(|s| matches!(s, Step::Restore { .. })) {
        fs.items().map_err(UndoError::Failed)?
    } else {
        Vec::new()
    };
    let mut gone: HashSet<Path> = HashSet::new();
    let mut arrived: HashMap<Path, Stamp> = HashMap::new();
    for step in steps {
        match step {
            Step::Restore { item, original } => {
                if !items.iter().any(|i| i.id == *item) {
                    return Err(UndoError::GoneFromTrash(*item));
                }
                free(fs, original)?;
                folder_there(fs, original)?;
            }
            Step::ReTrash { path, stamp } => {
                if gone.contains(path) {
                    return Err(UndoError::Changed(path.clone()));
                }
                let entry = match fs.stat(path) {
                    Ok(entry) => entry,
                    Err(FsError::NotFound(_) | FsError::NotAFolder(_)) => {
                        return Err(UndoError::Changed(path.clone()));
                    }
                    Err(e) => return Err(UndoError::Failed(e)),
                };
                if !entry.stamp.matches(stamp) {
                    return Err(UndoError::Changed(path.clone()));
                }
                gone.insert(path.clone());
            }
            Step::Remove {
                path,
                stamp,
                folder,
            } => {
                let entry = match fs.stat(path) {
                    Ok(entry) => entry,
                    Err(FsError::NotFound(_) | FsError::NotAFolder(_)) => {
                        return Err(UndoError::Changed(path.clone()));
                    }
                    Err(e) => return Err(UndoError::Failed(e)),
                };
                if *folder {
                    // Only what this action removes may be in it.
                    if entry.kind != EntryKind::Folder {
                        return Err(UndoError::Changed(path.clone()));
                    }
                    for child in fs.list(path).map_err(UndoError::Failed)? {
                        let at = path.join(&child.name);
                        let ours = steps
                            .iter()
                            .any(|s| matches!(s, Step::Remove { path: p, .. } if *p == at));
                        if !ours {
                            return Err(UndoError::Changed(at));
                        }
                    }
                } else if !entry.stamp.matches(stamp) {
                    return Err(UndoError::Changed(path.clone()));
                }
            }
            Step::Rename { now, back, stamp } => {
                // The steps run one after another, so each sees what the earlier ones
                // leave: a name they vacate is free, a name they fill holds their entry.
                let here = match arrived.get(now) {
                    Some(s) => Some(*s),
                    None if gone.contains(now) => None,
                    None => match fs.stat(now) {
                        Ok(entry) => Some(entry.stamp),
                        Err(FsError::NotFound(_) | FsError::NotAFolder(_)) => None,
                        Err(e) => return Err(UndoError::Failed(e)),
                    },
                };
                match here {
                    Some(s) if s.matches(stamp) => {}
                    _ => return Err(UndoError::Changed(now.clone())),
                }
                if arrived.contains_key(back) {
                    return Err(UndoError::Occupied(back.clone()));
                }
                if !gone.contains(back) {
                    free(fs, back)?;
                }
                folder_there(fs, back)?;
                arrived.remove(now);
                gone.insert(now.clone());
                gone.remove(back);
                arrived.insert(back.clone(), *stamp);
            }
        }
    }
    Ok(())
}
