//! `~/.config/alder/apps/editor.toml`. The two keys saving needs; the rest are #601's.

use alder_config::{Area, Fallback, Key, Kind, Schema};

pub static SAVE_AS_YOU_TYPE: Key = Key {
    path: "files.save_as_you_type",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "Write a file a moment after you stop typing. Off: Ctrl+S saves, and drafts still keep your text.",
    earlier: &[],
};
pub static KEEP_UNTITLED: Key = Key {
    path: "files.keep_untitled",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "Keep documents that have no file when Editor quits.",
    earlier: &[],
};
static KEYS: [Key; 2] = [SAVE_AS_YOU_TYPE, KEEP_UNTITLED];
/// Editor's configuration area.
pub static SCHEMA: Schema = Schema::new(Area::new("apps/editor"), &KEYS);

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
