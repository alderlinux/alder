use super::{Caret, Document, DocumentId, Origin, Pane, SaveState, State};
use alder_fileops::Name;
use alder_view::{Chip, EmptyState, IconName, Text, ViewError};

/// Built-in semantic modes Editor recognises without inspecting the buffer or disk.
///
/// Syntax highlighting in the edge crate is not restricted to this enum: any language known
/// to `GtkSourceView 5` is resolved from the document's filename and content type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Markdown,
    Rust,
    Toml,
    Shell,
    Plain,
}
impl Language {
    /// Human-readable name in the strip for built-in modes.
    pub fn label(self) -> Text {
        Text::new(match self {
            Self::Markdown => "Markdown",
            Self::Rust => "Rust",
            Self::Toml => "TOML",
            Self::Shell => "Shell",
            Self::Plain => "Plain text",
        })
    }

    /// Explicit `GtkSourceView 5` language id for built-in modes, or `None` to let
    /// `GtkSourceView` guess from the filename and content type.
    pub fn sourceview_id(self) -> Option<&'static str> {
        match self {
            Self::Markdown => Some("markdown"),
            Self::Rust => Some("rust"),
            Self::Toml => Some("toml"),
            Self::Shell => Some("sh"),
            Self::Plain => None,
        }
    }

    /// Whether Editor builds an outline (Markdown headings or tree-sitter symbols) for this mode.
    pub fn supports_outline(self) -> bool {
        matches!(self, Self::Markdown | Self::Rust | Self::Toml)
    }
}

/// Fallback `GtkSourceView 5` language id for filenames whose names or extensions are not always
/// covered by upstream language specs (for example `Containerfile`).
pub fn sourceview_hint(filename: &str) -> Option<&'static str> {
    let lower = filename.to_ascii_lowercase();
    if lower == "containerfile" || lower.ends_with(".containerfile") {
        return Some("docker");
    }
    if matches!(
        lower.as_str(),
        ".bashrc" | ".zshrc" | ".profile" | ".bash_profile"
    ) {
        return Some("sh");
    }
    None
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

impl Strip {
    /// Confirmed filename for language detection, or `None` for an untitled buffer.
    pub fn filename(&self) -> Option<&str> {
        (!self.untitled).then_some(self.name.as_str())
    }
}
/// One pane in a two-pane split window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneView {
    pub pane: Pane,
    pub id: DocumentId,
    pub name: Text,
    pub language: Language,
    pub caret: Caret,
    pub status: SaveState,
    pub focused: bool,
    pub failed: bool,
}

/// Two panes side by side, always in left-to-right order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitView {
    pub left: PaneView,
    pub right: PaneView,
}

impl SplitView {
    pub fn focused(&self) -> &PaneView {
        if self.left.focused {
            &self.left
        } else {
            &self.right
        }
    }

    pub fn unfocused(&self) -> &PaneView {
        if self.left.focused {
            &self.right
        } else {
            &self.left
        }
    }
}

/// Plain data for either the empty window or its open tabs and current strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowView {
    Empty(EmptyState),
    Documents {
        tabs: Vec<Tab>,
        strip: Strip,
        split: Option<SplitView>,
    },
}
pub(crate) fn name(origin: &Origin) -> Text {
    match origin {
        Origin::Untitled(n) => Text::new(format!("Untitled {}", n.0)),
        Origin::File(f, _) => Text::new(f.path.name().map_or("/", Name::as_str)),
    }
}
pub(crate) fn strip_for(d: &Document, save_as_you_type: bool) -> Strip {
    let (location, language) = match &d.origin {
        Origin::File(f, _) => (
            f.location.clone(),
            f.path.name().map_or(Language::Plain, language),
        ),
        Origin::Untitled(_) => (None, Language::Plain),
    };
    Strip {
        location,
        name: name(&d.origin),
        language,
        caret: d.caret,
        status: d.status,
        untitled: matches!(d.origin, Origin::Untitled(_)),
        autosaved: save_as_you_type && matches!(d.origin, Origin::File(..)),
        failed: d.save_failed(),
    }
}
fn pane_view(pane: Pane, id: DocumentId, d: &Document, focused: bool) -> PaneView {
    let language = match &d.origin {
        Origin::File(f, _) => f.path.name().map_or(Language::Plain, language),
        Origin::Untitled(_) => Language::Plain,
    };
    PaneView {
        pane,
        id,
        name: name(&d.origin),
        language,
        caret: d.caret,
        status: d.status,
        focused,
        failed: d.save_failed(),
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
    let split = state
        .split_panes()
        .and_then(|(left_id, right_id, focused)| {
            let left_doc = state.docs.get(&left_id)?;
            let right_doc = state.docs.get(&right_id)?;
            Some(SplitView {
                left: pane_view(Pane::Left, left_id, left_doc, focused == Pane::Left),
                right: pane_view(Pane::Right, right_id, right_doc, focused == Pane::Right),
            })
        });
    Ok(WindowView::Documents {
        tabs,
        strip: strip_for(d, state.settings.save_as_you_type),
        split,
    })
}
