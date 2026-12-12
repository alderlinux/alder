use crate::{Dye, IconName, Monogram, Text, Tone};

/// A small inline label: not focusable, so it carries no accessible label of its own; its
/// text is read in place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chip {
    /// The grove chip: a monogram tile in the grove's dye, then the grove's name.
    Grove {
        /// The letter on the tile.
        monogram: Monogram,
        /// The grove's colour.
        dye: Dye,
        /// The grove's name.
        name: Text,
    },
    /// A neutral tag with an optional icon (the "Grove" tag on a process row).
    Tag {
        /// A symbolic icon before the text.
        icon: Option<IconName>,
        /// The words.
        text: Text,
    },
    /// A status pill in a colour role ("Read only", "Not named").
    Pill {
        /// The role.
        tone: Tone,
        /// The words.
        text: Text,
    },
}
