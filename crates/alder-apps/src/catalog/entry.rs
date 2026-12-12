use alder_domain::AppId;
use core::fmt;

use super::mime::MimeType;

/// The name of the grove that exported an app (`X-Groves-Grove`). 1 to 63 characters: letters,
/// digits, `_`, `.` and `-`, starting with a letter or digit. This is this crate's own check;
/// `groves-core` is not a dependency of this module, and its stricter rule, if any, replaces
/// this one at the re-layout (#340).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GroveName(String);

impl GroveName {
    /// `None` if `text` is not a valid grove name.
    pub fn parse(text: &str) -> Option<Self> {
        let mut chars = text.chars();
        let first = chars.next()?;
        let ok = first.is_ascii_alphanumeric()
            && chars
                .clone()
                .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
            && text.chars().count() <= 63;
        ok.then(|| Self(text.to_owned()))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for GroveName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A themed icon name (`org.example.App`, `utilities-terminal`) or an absolute path, as a
/// desktop entry's `Icon=` writes it. Never empty.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IconName(String);

impl IconName {
    /// `None` for text that is empty after trimming.
    pub fn new(text: &str) -> Option<Self> {
        let t = text.trim();
        (!t.is_empty()).then(|| Self(t.to_owned()))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where an app came from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Origin {
    /// Installed in the image or layered on the host.
    Host,
    /// Installed from Flathub or another Flatpak remote (`X-Flatpak`).
    Flatpak,
    /// Exported by a grove (`X-Groves-Grove`). Starting it starts the grove.
    Grove(GroveName),
}

/// A named action of an app (`[Desktop Action id]`): "New Window", "New Private Window".
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Action {
    /// The action's identifier, as `Actions=` lists it.
    pub id: String,
    /// What it is called, untranslated.
    pub name: String,
}

/// One installed app. Plain data; the identity is [`AppEntry::id`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppEntry {
    /// The desktop-entry id without `.desktop`.
    pub id: AppId,
    /// The name the user reads.
    pub name: String,
    /// "Web Browser", "Text Editor": what kind of app it is.
    pub generic_name: Option<String>,
    /// Extra words that find it in the launcher.
    pub keywords: Vec<String>,
    /// The icon to draw.
    pub icon: Option<IconName>,
    /// The menu categories (`Utility`, `TerminalEmulator`, ...).
    pub categories: Vec<String>,
    /// What it opens, in the entry's order.
    pub mime_types: Vec<MimeType>,
    /// Its named actions, in the entry's order.
    pub actions: Vec<Action>,
    /// False for an entry that is `NoDisplay` or `Hidden`: it exists (it can handle a type) but is
    /// not listed.
    pub shown: bool,
    /// Where it came from.
    pub origin: Origin,
}

impl AppEntry {
    /// A shown host app with only a name; the rest is filled in with struct update syntax. For
    /// fixtures.
    pub fn new(id: AppId, name: &str) -> Self {
        Self {
            id,
            name: name.to_owned(),
            generic_name: None,
            keywords: Vec::new(),
            icon: None,
            categories: Vec::new(),
            mime_types: Vec::new(),
            actions: Vec::new(),
            shown: true,
            origin: Origin::Host,
        }
    }

    /// Whether the entry lists `mime` among what it opens.
    pub fn opens(&self, mime: &MimeType) -> bool {
        self.mime_types.contains(mime)
    }
}
