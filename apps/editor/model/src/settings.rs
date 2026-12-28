//! `~/.config/alder/apps/editor.toml`. The two keys saving needs; the rest are #601's.

pub use alder_config::areas::apps::editor::{KEEP_UNTITLED, SAVE_AS_YOU_TYPE, SCHEMA};

/// What the settings say, as the model uses them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub save_as_you_type: bool,
    pub keep_untitled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            save_as_you_type: true,
            keep_untitled: true,
        }
    }
}
