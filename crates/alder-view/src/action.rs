use crate::{ActionId, IconName, Label, Text};

/// How loudly a button asks to be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emphasis {
    /// An ordinary button.
    Plain,
    /// The one primary action of its surface (the accent).
    Primary,
    /// An action that destroys something.
    Danger,
}

/// Something the user can press: a button, an undo link, a menu item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    /// What the app's `update` receives.
    pub id: ActionId,
    /// The visible words.
    pub text: Text,
    /// The name assistive technology reads. Required.
    pub label: Label,
    /// An optional symbolic icon beside the words.
    pub icon: Option<IconName>,
    /// How it is drawn.
    pub emphasis: Emphasis,
    /// A disabled action is drawn and announced as unavailable.
    pub enabled: bool,
}

impl Action {
    /// A plain, enabled action with no icon.
    pub fn new(id: ActionId, text: Text, label: Label) -> Self {
        Self {
            id,
            text,
            label,
            icon: None,
            emphasis: Emphasis::Plain,
            enabled: true,
        }
    }

    /// The same action with an icon.
    #[must_use]
    pub fn with_icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The same action with another emphasis.
    #[must_use]
    pub fn with_emphasis(mut self, emphasis: Emphasis) -> Self {
        self.emphasis = emphasis;
        self
    }

    /// The same action, disabled.
    #[must_use]
    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }
}
