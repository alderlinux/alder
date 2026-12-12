use std::collections::BTreeSet;

use crate::{ActionId, Label, Lead, Text, ViewError};

/// The job a handoff does. A label names the job, never the product: the words for each are
/// `alder-ui::text::job`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    /// "Open in Terminal".
    Terminal,
    /// "Open in Editor".
    Editor,
    /// "Open in VS Code".
    VsCode,
    /// "Show in Files".
    ShowInFiles,
    /// "Open in Monitor".
    Monitor,
    /// "Open in Groves".
    Groves,
}

impl Job {
    /// Every job, in the order menus list them.
    pub const ALL: [Self; 6] = [
        Self::Terminal,
        Self::Editor,
        Self::VsCode,
        Self::ShowInFiles,
        Self::Monitor,
        Self::Groves,
    ];
}

/// Whether a handoff can run now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readiness {
    /// It runs.
    Ready,
    /// The grove is stopped: it starts first ("stopped, starts it first").
    StartsGroveFirst,
    /// Nothing handles it.
    Unavailable,
}

/// One handoff in an [`OpenIn`] group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenItem {
    /// What the app receives when it is chosen.
    pub id: ActionId,
    /// The job; the visible words come from it.
    pub job: Job,
    /// Whether it can run now.
    pub readiness: Readiness,
    /// The name assistive technology reads ("Open this folder in Terminal, in the rust grove"). Required.
    pub label: Label,
}

/// A titled group of handoffs ("On this computer", "In the rust grove"): drawn as menu rows or as
/// the header's row of buttons from this one value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenIn {
    /// The group's caption, if it has one.
    pub title: Option<Text>,
    /// The handoffs, the primary one first.
    pub items: Vec<OpenItem>,
}

impl OpenIn {
    /// Refuses a repeated item id with [`ViewError::DuplicateRow`].
    pub fn new(title: Option<Text>, items: Vec<OpenItem>) -> Result<Self, ViewError> {
        let mut seen = BTreeSet::new();
        if items.iter().any(|i| !seen.insert(&i.id)) {
            return Err(ViewError::DuplicateRow);
        }
        Ok(Self { title, items })
    }
}

/// An application offered in [`OpenWith`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// What the app receives when it is chosen.
    pub id: ActionId,
    /// The icon or tile.
    pub lead: Lead,
    /// The app's name.
    pub name: Text,
    /// The line under it ("Default for .md", "On this computer").
    pub detail: Option<Text>,
    /// The row's name for assistive technology. Required.
    pub label: Label,
}

/// A group of offers under a heading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfferGroup {
    /// "Suggested for Markdown", "In a grove".
    pub heading: Text,
    /// A short note after the heading ("the file is shared with it").
    pub note: Option<Text>,
    /// The offers.
    pub offers: Vec<Offer>,
}

/// The "Always use this app for ..." switch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Always {
    /// The words ("Always use this app for Markdown").
    pub text: Text,
    /// Whether it is on.
    pub on: bool,
    /// The switch's name. Required.
    pub label: Label,
}

/// The Open with dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenWith {
    /// The headline ("Open README.md with").
    pub title: Text,
    /// The dialog's name. Required.
    pub label: Label,
    /// What the search field says now.
    pub query: Text,
    /// The field's placeholder ("Search apps").
    pub placeholder: Text,
    /// The field's name. Required.
    pub search_label: Label,
    /// The groups, in order.
    pub groups: Vec<OfferGroup>,
    /// The "Other application..." row, if offered.
    pub other: Option<(ActionId, Text, Label)>,
    /// The chosen offer.
    pub selected: Option<ActionId>,
    /// The switch.
    pub always: Option<Always>,
    /// "Cancel".
    pub cancel: Text,
    /// "Open".
    pub open: Text,
}

impl OpenWith {
    /// Refuses a repeated offer id with [`ViewError::DuplicateRow`] and a `selected` that is not an
    /// offer with [`ViewError::UnknownSelection`].
    pub fn check(&self) -> Result<(), ViewError> {
        let mut seen = BTreeSet::new();
        for o in self.groups.iter().flat_map(|g| g.offers.iter()) {
            if !seen.insert(&o.id) {
                return Err(ViewError::DuplicateRow);
            }
        }
        if self.selected.as_ref().is_some_and(|s| !seen.contains(s)) {
            return Err(ViewError::UnknownSelection);
        }
        Ok(())
    }
}
