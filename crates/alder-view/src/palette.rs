use crate::sidebar::Lead;
use std::collections::BTreeSet;

use crate::{ActionId, Chip, Label, Text, ViewError};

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

/// Which parts of a title matched the query, as byte ranges into the title's text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks(Vec<(usize, usize)>);

impl Marks {
    /// Nothing is marked.
    pub const fn none() -> Self {
        Self(Vec::new())
    }

    /// Refuses ranges that are empty, out of order, overlapping, past the end of `text` or not on
    /// character boundaries with [`ViewError::BadMarks`].
    pub fn new(text: &Text, ranges: Vec<(usize, usize)>) -> Result<Self, ViewError> {
        let s = text.as_str();
        let mut at = 0;
        for (from, to) in &ranges {
            let ok = from < to
                && *from >= at
                && *to <= s.len()
                && s.is_char_boundary(*from)
                && s.is_char_boundary(*to);
            if !ok {
                return Err(ViewError::BadMarks);
            }
            at = *to;
        }
        Ok(Self(ranges))
    }

    /// The ranges, in order.
    pub fn ranges(&self) -> &[(usize, usize)] {
        &self.0
    }

    /// `text` cut into runs, each with whether it is marked.
    pub fn runs<'a>(&self, text: &'a str) -> Vec<(&'a str, bool)> {
        let mut out = Vec::new();
        let mut at = 0;
        for (from, to) in &self.0 {
            if let Some(plain) = text.get(at..*from).filter(|s| !s.is_empty()) {
                out.push((plain, false));
            }
            if let Some(hit) = text.get(*from..*to) {
                out.push((hit, true));
            }
            at = *to;
        }
        if let Some(rest) = text.get(at..).filter(|s| !s.is_empty()) {
            out.push((rest, false));
        }
        out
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
    /// The parts of the title that matched the query, drawn in the accent.
    pub marks: Marks,
    /// A second line ("On this computer, in ~/Projects/alder").
    pub subtitle: Option<Text>,
    /// A chip after the title (the grove a file or command belongs to).
    pub chip: Option<Chip>,
    /// The chord that runs it without the palette, one cap per key. Empty if it has none.
    pub keys: Vec<Keycap>,
    /// The name assistive technology reads. Required.
    pub label: Label,
    /// A disabled entry is shown but cannot be run.
    pub enabled: bool,
}

/// A run of entries under one caption ("Files", "Commands").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteGroup {
    /// The caption, shown in small capitals; none for an ungrouped list.
    pub caption: Option<Text>,
    /// The entries, best first. The caller ranked them.
    pub entries: Vec<PaletteEntry>,
}

/// One hint of the footer ("↑↓ to move").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    /// The keys.
    pub keys: Vec<Keycap>,
    /// What they do.
    pub text: Text,
}

/// A command palette: the field, the ranked groups, which entry is chosen, and the footer.
/// The query and the ranking belong to the app; this only shows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    /// The dialog's name ("Command palette"). Required.
    pub label: Label,
    /// What the field says now.
    pub query: Text,
    /// What the empty field says ("Type a command or a file name").
    pub placeholder: Text,
    /// The name of the field for assistive technology. Required.
    pub field_label: Label,
    /// The groups, in order.
    pub groups: Vec<PaletteGroup>,
    /// The chosen entry (Enter runs it); none when nothing matches.
    pub selected: Option<ActionId>,
    /// The footer's hints.
    pub hints: Vec<Hint>,
}

impl Palette {
    /// Refuses a repeated entry id with [`ViewError::DuplicateRow`] and a `selected` that is not
    /// an entry with [`ViewError::UnknownSelection`].
    pub fn new(
        label: Label,
        field_label: Label,
        query: Text,
        placeholder: Text,
        groups: Vec<PaletteGroup>,
        selected: Option<ActionId>,
        hints: Vec<Hint>,
    ) -> Result<Self, ViewError> {
        let mut seen = BTreeSet::new();
        for e in groups.iter().flat_map(|g| g.entries.iter()) {
            if !seen.insert(&e.id) {
                return Err(ViewError::DuplicateRow);
            }
        }
        if selected.as_ref().is_some_and(|id| !seen.contains(id)) {
            return Err(ViewError::UnknownSelection);
        }
        Ok(Self {
            label,
            query,
            placeholder,
            field_label,
            groups,
            selected,
            hints,
        })
    }
}
