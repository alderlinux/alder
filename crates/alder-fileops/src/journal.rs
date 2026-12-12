//! The undo journal (#325): what was done to the Trash, to names and to places, and the way
//! back. A Trash, a rename and a same-device move can be undone; a copy and a permanent
//! deletion cannot, and are never recorded.
//!
//! The claim (F8 `undo_is_inverse`): applying the recorded undo to the result restores names and
//! places (and entry identities and times), and refuses with a typed [`UndoError`] when anything
//! the undo depends on has changed since: the moved entry's [`Stamp`], the old place being free,
//! its folder still there, the item still in the Trash. A refused undo changes nothing: every
//! condition is checked before the first effect. It never guesses (no merging, no fresh name).

use alder_view as view;

use crate::job::Done;
use crate::{EntryKind, FsError, Name, Path, Stamp, Trash, TrashId, Tree};

/// How many undoable actions the journal keeps.
pub const KEPT: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    /// Put an item back from the Trash.
    Restore { item: TrashId, original: Path },
    /// Rename what is at `now` (which must still be `stamp`) back to `back`.
    Rename { now: Path, back: Path, stamp: Stamp },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum What {
    Trash,
    Move,
    Rename { from: Name, to: Name },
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
        self.steps.len()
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
            What::Move => format!("Moved {items}"),
            What::Rename { from, to } => format!("Renamed {from} to {to}"),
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
        let total = left.len();
        while let Some(step) = left.first().cloned() {
            let result = match &step {
                Step::Restore { item, .. } => fs.restore(*item).map(|_| ()),
                Step::Rename { now, back, .. } => fs
                    .rename(now, back, crate::RenameMode::NoReplace)
                    .map(|_| ()),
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
    let items = fs.items().map_err(UndoError::Failed)?;
    for step in steps {
        match step {
            Step::Restore { item, original } => {
                if !items.iter().any(|i| i.id == *item) {
                    return Err(UndoError::GoneFromTrash(*item));
                }
                free(fs, original)?;
                folder_there(fs, original)?;
            }
            Step::Rename { now, back, stamp } => {
                match fs.stat(now) {
                    Ok(entry) if entry.stamp.matches(stamp) => {}
                    Ok(_) | Err(FsError::NotFound(_) | FsError::NotAFolder(_)) => {
                        return Err(UndoError::Changed(now.clone()));
                    }
                    Err(e) => return Err(UndoError::Failed(e)),
                }
                free(fs, back)?;
                folder_there(fs, back)?;
            }
        }
    }
    Ok(())
}
