use crate::sidebar::Lead;
use crate::{ActionId, Label, Text, ViewError};

/// One key as printed on a keycap ("Ctrl", "Shift", "P", "↵").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keycap(String);

impl Keycap {
    /// Refuses an empty keycap with [`ViewError::EmptyKeycap`].
    pub fn new(key: impl Into<String>) -> Result<Self, ViewError> {
        let key = key.into();
        if key.is_empty() {
            Err(ViewError::EmptyKeycap)
        } else {
            Ok(Self(key))
        }
    }

    /// The printed key.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One line of a command palette or the launcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteEntry {
    /// What the app receives when the entry is run.
    pub id: ActionId,
    /// The icon or tile before the title.
    pub lead: Lead,
    /// The title.
    pub title: Text,
    /// A second line ("On this computer, in ~/Projects/alder").
    pub subtitle: Option<Text>,
    /// The chord that runs it without the palette, one cap per key. Empty if it has none.
    pub keys: Vec<Keycap>,
    /// The name assistive technology reads. Required.
    pub label: Label,
    /// A disabled entry is shown but cannot be run.
    pub enabled: bool,
}
