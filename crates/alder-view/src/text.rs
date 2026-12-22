use crate::ViewError;

/// User-visible text, supplied by the caller already worded, translated and formatted.
///
/// This crate never builds a `Text` from parts. It may be empty (an absent value is
/// `Option<Text>`, not an empty one, by convention).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text(String);

impl Text {
    /// Wraps finished text.
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The name assistive technology reads for a focusable thing. Never empty.
///
/// Required of every [`Action`](crate::Action), [`Row`](crate::Row),
/// [`Sidebar`](crate::Sidebar), [`Meter`](crate::Meter), [`Progress`](crate::Progress),
/// [`Series`](crate::Series) and [`PaletteEntry`](crate::PaletteEntry). It says what the
/// thing is or does ("Eject KINGSTON"), not how it looks ("grey arrow").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label(String);

impl Label {
    /// Refuses an empty or white-space-only label with [`ViewError::EmptyLabel`].
    pub fn new(label: impl Into<String>) -> Result<Self, ViewError> {
        let label = label.into();
        if label.trim().is_empty() {
            Err(ViewError::EmptyLabel)
        } else {
            Ok(Self(label))
        }
    }

    /// The label.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn valid_id(s: &str) -> bool {
    !s.is_empty() && !s.chars().any(char::is_whitespace)
}

macro_rules! id_type {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub struct $name(String);

        impl $name {
            /// Refuses an empty id, or one with white space, with [`ViewError::BadId`].
            pub fn new(id: impl Into<String>) -> Result<Self, ViewError> {
                let id = id.into();
                if valid_id(&id) { Ok(Self(id)) } else { Err(ViewError::BadId) }
            }

            /// The id.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}

id_type!(
    /// What an app's `update` receives when the user triggers an [`Action`](crate::Action)
    /// or a [`PaletteEntry`](crate::PaletteEntry). The app chooses the spelling; for a
    /// command it is the command's id.
    ActionId
);
id_type!(
    /// Identifies a [`Row`](crate::Row) within one [`Sidebar`](crate::Sidebar).
    RowId
);

/// The name of a symbolic icon in the kit's icon set (`"house"`, `"folder-git-2"`).
///
/// Only the spelling is checked here; `alder-ui` owns the set and shows a visible
/// placeholder for a name it does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconName(String);

impl IconName {
    /// Refuses anything but lower-case ASCII letters, digits and `-`, and a name that ends
    /// `-symbolic` (the kit adds that suffix itself), with [`ViewError::BadIconName`].
    pub fn new(name: impl Into<String>) -> Result<Self, ViewError> {
        let name = name.into();
        if is_icon_name(&name) {
            Ok(Self(name))
        } else {
            Err(ViewError::BadIconName)
        }
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// For [`icon_name!`](crate::icon_name), which has checked `name` at compile time.
    #[doc(hidden)]
    pub fn from_checked_literal(name: &'static str) -> Self {
        Self(name.to_owned())
    }
}

/// Whether [`IconName::new`] takes `name`; `const`, so a name written in the source can be checked
/// when it is compiled.
pub const fn is_icon_name(name: &str) -> bool {
    let mut rest = name.as_bytes();
    if rest.is_empty()
        || matches!(
            rest,
            [.., b'-', b's', b'y', b'm', b'b', b'o', b'l', b'i', b'c']
        )
    {
        return false;
    }
    while let [c, tail @ ..] = rest {
        if !(c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-') {
            return false;
        }
        rest = tail;
    }
    true
}

/// An [`IconName`] written in the source: `icon_name!("wifi")`. A bad name does not compile, so
/// there is no error to handle.
///
/// ```compile_fail
/// let _ = alder_view::icon_name!("Not an icon");
/// ```
///
/// Nor does a name that already ends `-symbolic`:
///
/// ```compile_fail
/// let _ = alder_view::icon_name!("folder-symbolic");
/// ```
#[macro_export]
macro_rules! icon_name {
    ($name:literal) => {{
        const { assert!($crate::is_icon_name($name), "not an icon name") };
        $crate::IconName::from_checked_literal($name)
    }};
}

/// The icon name of an app's full-colour tile, as its desktop entry's `Icon=` gives it
/// (`dev.alderlinux.Files`). Never a symbolic glyph: that is [`IconName`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppIconName(String);

impl AppIconName {
    /// Refuses anything but ASCII letters, digits, `.`, `_` and `-`, and a name that ends
    /// `-symbolic`, with [`ViewError::BadIconName`].
    pub fn new(name: impl Into<String>) -> Result<Self, ViewError> {
        let name = name.into();
        let ok = !name.is_empty()
            && !name.ends_with("-symbolic")
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
        if ok {
            Ok(Self(name))
        } else {
            Err(ViewError::BadIconName)
        }
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The one letter on a grove's monogram tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Monogram(char);

impl Monogram {
    /// Refuses anything but a letter or digit with [`ViewError::BadMonogram`].
    pub fn new(letter: char) -> Result<Self, ViewError> {
        if letter.is_alphanumeric() {
            Ok(Self(letter))
        } else {
            Err(ViewError::BadMonogram)
        }
    }

    /// The character.
    pub fn letter(self) -> char {
        self.0
    }
}

/// A ratio from 0 to 1000 (tenths of a percent): a meter's fill, a progress ring, a chart
/// point as a fraction of its axis. Integers keep views comparable in tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Permille(u16);

impl Permille {
    /// Nothing.
    pub const ZERO: Self = Self(0);
    /// Everything.
    pub const FULL: Self = Self(1000);

    /// Refuses a value above 1000 with [`ViewError::OutOfRange`].
    pub fn new(value: u16) -> Result<Self, ViewError> {
        if value <= 1000 {
            Ok(Self(value))
        } else {
            Err(ViewError::OutOfRange)
        }
    }

    /// `part` out of `whole`, clamped to 0..=1000; `None` when `whole` is 0 or the
    /// arithmetic would overflow.
    pub fn of(part: u64, whole: u64) -> Option<Self> {
        if whole == 0 {
            return None;
        }
        let scaled = part.checked_mul(1000)?.checked_div(whole)?;
        let clamped = u16::try_from(scaled.min(1000)).ok()?;
        Some(Self(clamped))
    }

    /// The value, 0..=1000.
    pub fn get(self) -> u16 {
        self.0
    }
}
