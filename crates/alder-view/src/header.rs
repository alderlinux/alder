use crate::{Action, ActionId, IconName, Label, Lead, Text, Tone};

/// One step of a path field: a place and the name of that place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    /// A glyph before the text (the house for Home).
    pub icon: Option<IconName>,
    /// The visible words.
    pub text: Text,
    /// The name assistive technology reads. Required: the crumb is a button.
    pub label: Label,
}

/// One tab in an app's tab strip (Files, Editor, Terminal).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    /// Identifies the tab to the caller when selected or closed.
    pub id: ActionId,
    /// The visible title.
    pub title: Text,
    /// The name assistive technology reads for the tab button.
    pub label: Label,
    /// Optional hover tooltip (such as the full file or folder path).
    pub tooltip: Option<Text>,
    /// Optional leading glyph, app icon or grove monogram.
    pub lead: Lead,
    /// Whether this tab is the active one.
    pub current: bool,
    /// Optional status dot (dirty indicator, running/finished/failed activity).
    pub indicator: Option<Tone>,
    /// Accessible label for the close button; `None` hides the close button.
    pub close_label: Option<Label>,
}

/// What stands in the middle of an app's header bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderForm {
    /// The app or page's title (Monitor, Settings).
    Title(Text),
    /// The path field (Files): the crumbs from the root to here; the last is the current
    /// place.
    Path(Vec<Crumb>),
    /// A scrollable tab strip (Terminal, Editor, Files).
    Tabs(Vec<Tab>),
}

/// A header button and whether it is switched on (the view switch's current half, an open
/// details pane).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    /// What it does.
    pub action: Action,
    /// Drawn pressed in.
    pub active: bool,
}

/// An app window's header bar. The window's own three buttons are not part of it: the
/// frame draws them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// Buttons before the middle (back and forward).
    pub leading: Vec<Tool>,
    /// The title or the path field.
    pub form: HeaderForm,
    /// Buttons after the middle (search, view switch, menu), left to right.
    pub trailing: Vec<Tool>,
}
