use super::{Caret, DocumentId, Origin, SaveState, State};
use alder_fileops::Name;
use alder_view::{Chip, EmptyState, IconName, Text, ViewError};

/// Languages recognised without inspecting the buffer or disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Markdown,
    Rust,
    Toml,
    Shell,
    Plain,
}
impl Language {
    /// Human-readable name in the strip.
    pub fn label(self) -> Text {
        Text::new(match self {
            Self::Markdown => "Markdown",
            Self::Rust => "Rust",
            Self::Toml => "TOML",
            Self::Shell => "Shell",
            Self::Plain => "Plain text",
        })
    }
}
/// Classify by the last suffix (case-insensitively), or a shell's dotfile name.
pub fn language(name: &Name) -> Language {
    let name = name.as_str().to_ascii_lowercase();
    if matches!(
        name.as_str(),
        ".bashrc" | ".zshrc" | ".profile" | ".bash_profile"
    ) {
        return Language::Shell;
    }
    match name.rsplit_once('.').map(|(_, ext)| ext) {
        Some("md" | "markdown") => Language::Markdown,
        Some("rs") => Language::Rust,
        Some("toml") => Language::Toml,
        Some("sh" | "bash" | "zsh") => Language::Shell,
        _ => Language::Plain,
    }
}
/// One tab in opening order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub id: DocumentId,
    pub name: Text,
    pub current: bool,
    pub grove: Option<Chip>,
    pub status: SaveState,
    /// The last save failed: the tab warns until one lands.
    pub failed: bool,
}
/// The location and cursor strip describes the current document only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strip {
    pub location: Option<Chip>,
    pub name: Text,
    pub language: Language,
    pub caret: Caret,
    pub status: SaveState,
    /// No file yet. A saved file without a presentation chip is not untitled.
    pub untitled: bool,
    /// The file is written as the person types.
    pub autosaved: bool,
    /// The last save failed and none has landed since.
    pub failed: bool,
}
/// Plain data for either the empty window or its open tabs and current strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowView {
    Empty(EmptyState),
    Documents { tabs: Vec<Tab>, strip: Strip },
}
pub(crate) fn name(origin: &Origin) -> Text {
    match origin {
        Origin::Untitled(n) => Text::new(format!("Untitled {}", n.0)),
        Origin::File(f, _) => Text::new(f.path.name().map_or("/", Name::as_str)),
    }
}
/// Map the window model to data, without consulting a widget or asking about files.
pub fn view(state: &State) -> Result<WindowView, ViewError> {
    let Some(d) = state.current.and_then(|id| state.docs.get(&id)) else {
        return Ok(WindowView::Empty(EmptyState {
            icon: IconName::new("file-text")?,
            title: Text::new("No file open"),
            body: None,
            actions: Vec::new(),
        }));
    };
    let tabs = state
        .docs
        .iter()
        .map(|(&id, d)| Tab {
            id,
            name: name(&d.origin),
            current: state.current == Some(id),
            grove: match &d.origin {
                Origin::File(file, _) => file
                    .location
                    .clone()
                    .filter(|c| matches!(c, Chip::Grove { .. })),
                Origin::Untitled(_) => None,
            },
            status: d.status,
            failed: d.save_failed(),
        })
        .collect();
    let (location, language) = match &d.origin {
        Origin::File(f, _) => (
            f.location.clone(),
            f.path.name().map_or(Language::Plain, language),
        ),
        Origin::Untitled(_) => (None, Language::Plain),
    };
    Ok(WindowView::Documents {
        tabs,
        strip: Strip {
            location,
            name: name(&d.origin),
            language,
            caret: d.caret,
            status: d.status,
            untitled: matches!(d.origin, Origin::Untitled(_)),
            autosaved: state.settings.save_as_you_type && matches!(d.origin, Origin::File(..)),
            failed: d.save_failed(),
        },
    })
}
