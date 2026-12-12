//! What a restore would do, and the one answer that lets it replace anything.

use alder_fileops::Name;

use crate::types::Counts;

/// How a file in the backup compares with the same path in Home.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Difference {
    /// Not in Home: a restore adds it.
    New,
    /// In Home with the same content: nothing to do.
    Identical,
    /// In Home with other content: only a [`Choice`] decides.
    Differs,
}

/// What the dialog's buttons yield: "Keep the files on this computer" or "Use the backup's files".
/// Neither is preselected. It is not a [`Choice`] until it goes through [`choose`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    KeepMine,
    UseBackup,
}

/// The answer to the one question a restore asks when files differ. It has no `Default` and no
/// public constructor except [`choose`], so a restore cannot be started with a choice nobody
/// made (HB2). `UseBackup` moves the files here to the Trash first; nothing is ever removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice(Answer);

/// Makes a [`Choice`] from the dialog's answer. Call it from the dialog's handler, nowhere else.
pub fn choose(answer: Answer) -> Choice {
    Choice(answer)
}

impl Choice {
    pub fn answer(self) -> Answer {
        self.0
    }
    pub fn uses_backup(self) -> bool {
        self.0 == Answer::UseBackup
    }
}

/// What a restore will do, shown before anything is written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RestorePreview {
    pub new: Counts,
    pub identical: Counts,
    pub differs: Counts,
    /// Groves that will be rebuilt: no grove has the name.
    pub rebuilt: Vec<Name>,
    /// Groves whose name is taken: skipped, never replaced.
    pub name_taken: Vec<Name>,
}

impl RestorePreview {
    pub fn counts(&self, d: Difference) -> Counts {
        match d {
            Difference::New => self.new,
            Difference::Identical => self.identical,
            Difference::Differs => self.differs,
        }
    }

    /// Whether the dialog must ask: some file differs, so Restore stays disabled until a choice.
    pub fn needs_choice(&self) -> bool {
        self.differs.files > 0
    }
}
