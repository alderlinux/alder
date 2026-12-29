//! New folder and New document (#789): make it where the person is, with a proposed name, and
//! record it so Undo removes exactly what was made.
//!
//! The proposed name is "New folder" or "New document.txt". If that is taken, the kernel's "keep
//! both" naming chooses the next one ([`alder_fileops_kernel::fresh_name`]): "New folder (2)". There
//! is no second rule for it. Nothing is ever overwritten: a folder is made with
//! [`Tree::create_folder`] and a document with [`Tree::write`] and [`WriteMode::CreateNew`].

use std::collections::BTreeSet;

use alder_fileops::job::Done;
use alder_fileops::{FsError, Name, Path, Tree, WriteMode};
use alder_view as view;

use super::{Jobs, RenameRefusal};

/// What to make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Make {
    /// An empty folder.
    Folder,
    /// An empty plain text file.
    Document,
}

/// Ids of the two commands, in the keymap, the empty state and the folder's menu.
pub const NEW_FOLDER: &str = "new.folder";
pub const NEW_DOCUMENT: &str = "new.document";

impl Make {
    /// The command's id.
    pub const fn command(self) -> &'static str {
        match self {
            Make::Folder => NEW_FOLDER,
            Make::Document => NEW_DOCUMENT,
        }
    }

    /// The command's words.
    pub const fn title(self) -> &'static str {
        match self {
            Make::Folder => "New folder",
            Make::Document => "New document",
        }
    }

    /// The command for an id, if it is one of these.
    pub fn of_command(id: &str) -> Option<Make> {
        [Make::Folder, Make::Document]
            .into_iter()
            .find(|m| m.command() == id)
    }

    /// The name proposed when nothing is in the way.
    const fn base(self) -> &'static str {
        match self {
            Make::Folder => "New folder",
            Make::Document => "New document.txt",
        }
    }

    /// The name to make: the base, or the kernel's next free one.
    pub fn proposed(self, taken: &BTreeSet<Name>) -> Option<Name> {
        let base = Name::new(self.base()).ok()?;
        if !taken.contains(&base) {
            return Some(base);
        }
        let kernel_taken: Vec<alder_fileops_kernel::Name> = taken
            .iter()
            .map(|n| alder_fileops_kernel::Name(n.as_str().as_bytes().to_vec()))
            .collect();
        let refs: Vec<&alder_fileops_kernel::Name> = kernel_taken.iter().collect();
        let fresh = alder_fileops_kernel::fresh_name(
            &alder_fileops_kernel::Name(base.as_str().as_bytes().to_vec()),
            self == Make::Folder,
            &refs,
        )?;
        Name::new(&String::from_utf8(fresh.0).ok()?).ok()
    }
}

/// Checks a typed name against the others in the folder: `None` is fine, `Some` says why not in
/// one sentence. `own` is the name the item has now (it may be kept).
pub fn refusal(typed: &str, own: Option<&Name>, taken: &BTreeSet<Name>) -> Option<RenameRefusal> {
    match super::check_name(typed) {
        Err(why) => Some(why),
        Ok(name) if Some(&name) == own => None,
        Ok(name) if taken.contains(&name) => Some(RenameRefusal::Taken(name)),
        Ok(_) => None,
    }
}

/// Why making something failed, in a sentence for the toast.
pub fn failure_words(make: Make, error: &FsError) -> String {
    let what = match make {
        Make::Folder => "a folder",
        Make::Document => "a document",
    };
    let why = if matches!(error, FsError::PermissionDenied(_)) {
        "you do not have permission to add things here".to_owned()
    } else if matches!(error, FsError::NoSpace(_)) {
        "there is no space left".to_owned()
    } else if matches!(error, FsError::NotFound(_) | FsError::NotAFolder(_)) {
        "the folder is no longer there".to_owned()
    } else if matches!(error, FsError::Exists(_)) {
        "something with that name is already there".to_owned()
    } else {
        error.to_string()
    };
    format!("Could not make {what}: {why}.")
}

/// What was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Created {
    /// Where.
    pub path: Path,
    /// What it was.
    pub make: Make,
    /// The toast, with Undo.
    pub toast: view::Toast,
}

impl Jobs {
    /// Makes a folder or an empty document in `folder`, under the proposed name, and records it
    /// for Undo. A failure leaves nothing behind (the port makes it whole or not at all).
    ///
    /// # Errors
    /// The port's, which [`failure_words`] puts in a sentence; a read-only folder is
    /// [`FsError::PermissionDenied`].
    pub fn create<F: Tree>(
        &mut self,
        fs: &mut F,
        folder: &Path,
        make: Make,
    ) -> Result<Created, FsError> {
        let taken: BTreeSet<Name> = fs.list(folder)?.into_iter().map(|e| e.name).collect();
        let name = make.proposed(&taken).ok_or(FsError::Io)?;
        let path = folder.join(&name);
        let done = match make {
            Make::Folder => {
                let entry = fs.create_folder(&path)?;
                Done::MadeFolder {
                    path: path.clone(),
                    stamp: entry.stamp,
                }
            }
            Make::Document => {
                let stamp = fs.write(&path, b"", WriteMode::CreateNew)?;
                Done::Renamed {
                    from: path.clone(),
                    to: path.clone(),
                    stamp,
                }
            }
        };
        self.journal.record_created(fs, false, &[done]);
        let text = match make {
            Make::Folder => format!("Made the folder “{name}”"),
            Make::Document => format!("Made the document “{name}”"),
        };
        let undo = view::Action::new(
            view::ActionId::new(alder_fileops::journal::ACTION_UNDO)
                .ok()
                .ok_or(FsError::Io)?,
            view::Text::new("Undo"),
            view::Label::new(format!("Undo: {text}"))
                .ok()
                .ok_or(FsError::Io)?,
        );
        self.last_text = None;
        self.custom_toast = Some(text.clone());
        Ok(Created {
            path,
            make,
            toast: view::Toast {
                text: view::Text::new(text),
                tone: view::Tone::Neutral,
                undo: Some(undo),
            },
        })
    }
}
