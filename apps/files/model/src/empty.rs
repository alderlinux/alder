//! The empty folder (#789, `15q`): it says so, explains drag and paste, and offers the two
//! things that can be made. A folder that has files but shows none because hidden files are not
//! shown says that instead.
//!
//! The mockup's second point, one line offering the photos on a stick, is not here: see the
//! pull request for #789 (`Volumes` knows a volume's label, space and whether it ejects, not what
//! files it holds or which of them belong in this folder's place).

use alder_view::{Action, ActionId, EmptyState, IconName, Label, Text, ViewError};

use crate::jobs::Make;
use crate::{Load, State};

impl State {
    /// What to draw in place of an empty listing, `None` while loading, after a failed read or
    /// when there is anything to list.
    ///
    /// # Errors
    /// Only a malformed label or icon, which the fixed text here never has.
    pub fn empty_folder(&self) -> Result<Option<EmptyState>, ViewError> {
        if self.current().is_none() || self.load != Load::Idle || !self.entries().is_empty() {
            return Ok(None);
        }
        let (title, body) = match self.listing.hidden {
            0 => (
                "This folder is empty",
                "Drag files here from another window, or paste what you copied with Ctrl+V."
                    .to_owned(),
            ),
            n => (
                "Only hidden files are here",
                format!(
                    "Hidden files are not shown. This folder has {n} hidden {}.",
                    if n == 1 { "item" } else { "items" }
                ),
            ),
        };
        let mut actions = Vec::new();
        for (make, icon) in [(Make::Folder, "folder"), (Make::Document, "file")] {
            let mut action = Action::new(
                ActionId::new(make.command())?,
                Text::new(make.title()),
                Label::new(make.title())?,
            )
            .with_icon(IconName::new(icon)?);
            action.enabled = self.can_make_here();
            actions.push(action);
        }
        Ok(Some(EmptyState {
            icon: IconName::new("folder-open")?,
            title: Text::new(title),
            body: Some(Text::new(body)),
            actions,
        }))
    }
}
