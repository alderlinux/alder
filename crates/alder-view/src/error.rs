use core::fmt;

/// Why a constructor in this crate refused its input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewError {
    /// An accessible [`Label`](crate::Label) was empty or only white space.
    EmptyLabel,
    /// An identifier ([`ActionId`](crate::ActionId), [`RowId`](crate::RowId)) was empty
    /// or contained white space.
    BadId,
    /// An [`IconName`](crate::IconName) was not lower-case ASCII letters, digits and `-`,
    /// or ended `-symbolic`.
    BadIconName,
    /// A [`Monogram`](crate::Monogram) was not a letter or digit.
    BadMonogram,
    /// A [`Keycap`](crate::Keycap) was empty.
    EmptyKeycap,
    /// A [`Permille`](crate::Permille) was above 1000.
    OutOfRange,
    /// Two rows of one [`Sidebar`](crate::Sidebar) had the same id.
    DuplicateRow,
    /// A sidebar's selected row is not one of its rows.
    UnknownSelection,
    /// A [`Confirm`](crate::Confirm) had one action for both buttons.
    SameAction,
    /// A [`Conflict`](crate::Conflict) offered no way to resolve it.
    NoChoices,
    /// A table row did not have one figure for each column.
    ColumnMismatch,
    /// A [`Marks`](crate::Marks) range was empty, out of order, overlapping, past the text or not
    /// on a character boundary.
    BadMarks,
}

impl fmt::Display for ViewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self {
            Self::EmptyLabel => "an accessible label must not be empty",
            Self::BadId => "an identifier must be non-empty and contain no white space",
            Self::BadIconName => {
                "an icon name is lower-case ASCII letters, digits and '-', without '-symbolic'"
            }
            Self::BadMonogram => "a monogram is one letter or digit",
            Self::EmptyKeycap => "a keycap must not be empty",
            Self::OutOfRange => "a permille is at most 1000",
            Self::DuplicateRow => "two rows of one sidebar have the same id",
            Self::UnknownSelection => "the selected row is not in the sidebar",
            Self::SameAction => "a confirmation's two buttons need different actions",
            Self::NoChoices => "a conflict needs at least one way to resolve it",
            Self::ColumnMismatch => "a table row needs one figure for each column",
            Self::BadMarks => {
                "marks must be ordered, non-empty, inside the text and on character boundaries"
            }
        };
        f.write_str(what)
    }
}

impl core::error::Error for ViewError {}
