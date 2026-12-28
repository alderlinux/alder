//! Configuration schemas for Alder's fixed core apps (`apps/<name>.toml`).
//!
//! Each app's model crate re-exports its own module from here so keys stay declared in one place
//! without needing a separate `alder-app-schemas` crate or a ring exemption (#1531).

use crate::Schema;

/// `~/.config/alder/apps/editor.toml`.
pub mod editor {
    use crate::{Area, Fallback, Key, Kind, Schema};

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
}

/// `~/.config/alder/apps/files.toml`.
pub mod files {
    use crate::{Area, Fallback, Key, Kind, Schema};

    /// Disable all Git work as well as its presentation.
    pub static GIT_SHOW: Key = Key {
        path: "git.show",
        kind: Kind::Bool,
        fallback: Fallback::Bool(true),
        description: "Show the project row, Git badges and ignored entries dimmed.",
        earlier: &[],
    };
    /// Keys in apps/files.toml.
    pub static FILES: Schema = Schema::new(Area::new("apps/files"), &[GIT_SHOW]);
}

/// `~/.config/alder/apps/terminal.toml`.
pub mod terminal {
    use crate::{Area, Fallback, Key, Kind, Schema};

    /// What a tab does when its grove is stopped.
    pub static WHEN_STOPPED: Key = Key {
        path: "tabs.when-stopped",
        kind: Kind::OneOf(&["start", "ask"]),
        fallback: Fallback::Text("start"),
        description: "A tab in a stopped grove: \"start\" the grove, or \"ask\" first.",
        earlier: &[],
    };
    /// What a tab does when there is no grove.
    pub static WITHOUT_GROVE: Key = Key {
        path: "tabs.without-grove",
        kind: Kind::OneOf(&["host", "groves"]),
        fallback: Fallback::Text("host"),
        description: "With no grove: \"host\" opens Alder (system) and offers to make a grove, \"groves\" opens Groves.",
        earlier: &[],
    };
    /// The colour line under the current tab.
    pub static COLOUR_BY_GROVE: Key = Key {
        path: "tabs.colour-by-grove",
        kind: Kind::Bool,
        fallback: Fallback::Bool(true),
        description: "Colour the line under the current tab, and the split labels, by grove.",
        earlier: &[],
    };
    /// The text family.
    pub static FONT: Key = Key {
        path: "text.font",
        kind: Kind::Text,
        fallback: Fallback::Text(""),
        description: "The text family; empty is Alder's mono family.",
        earlier: &[],
    };
    /// The text size.
    pub static SIZE: Key = Key {
        path: "text.size",
        kind: Kind::Num {
            min: 6.0,
            max: 72.0,
        },
        fallback: Fallback::Num(13.5),
        description: "The text size in points. Ctrl+ and Ctrl- change one window and are not saved.",
        earlier: &[],
    };
    /// Ligatures.
    pub static LIGATURES: Key = Key {
        path: "text.ligatures",
        kind: Kind::Bool,
        fallback: Fallback::Bool(true),
        description: "Draw ligatures where the font has them.",
        earlier: &[],
    };
    /// The colour theme.
    pub static THEME: Key = Key {
        path: "colours.theme",
        kind: Kind::OneOf(&["desk", "light", "dark"]),
        fallback: Fallback::Text("desk"),
        description: "\"desk\" follows the desk; \"light\" is Alder Light; \"dark\" is Alder Dark.",
        earlier: &[],
    };
    /// The cursor's shape.
    pub static CURSOR_SHAPE: Key = Key {
        path: "cursor.shape",
        kind: Kind::OneOf(&["block", "bar", "underline"]),
        fallback: Fallback::Text("block"),
        description: "The cursor: \"block\", \"bar\" or \"underline\".",
        earlier: &[],
    };
    /// Whether the cursor blinks.
    pub static CURSOR_BLINK: Key = Key {
        path: "cursor.blink",
        kind: Kind::Bool,
        fallback: Fallback::Bool(false),
        description: "Blink the cursor; it stops after 10 seconds without typing.",
        earlier: &[],
    };
    /// The gutter.
    pub static MARKS: Key = Key {
        path: "commands.marks",
        kind: Kind::Bool,
        fallback: Fallback::Bool(true),
        description: "The gutter: each command's status, and its time when over a second.",
        earlier: &[],
    };
    /// Finish notifications.
    pub static NOTIFY: Key = Key {
        path: "commands.notify",
        kind: Kind::Bool,
        fallback: Fallback::Bool(true),
        description: "Notify when a command finishes in a hidden tab.",
        earlier: &[],
    };
    /// How long a command must have run to notify.
    pub static NOTIFY_AFTER: Key = Key {
        path: "commands.notify-after",
        kind: Kind::Int {
            min: 0,
            max: 86_400,
        },
        fallback: Fallback::Int(10),
        description: "Seconds a command must have run before it notifies.",
        earlier: &[],
    };
    /// Scrollback.
    pub static SCROLLBACK: Key = Key {
        path: "scrollback.lines",
        kind: Kind::Int {
            min: 0,
            max: 1_000_000,
        },
        fallback: Fallback::Int(10_000),
        description: "Lines kept above the screen.",
        earlier: &[],
    };

    static KEYS: [Key; 13] = [
        WHEN_STOPPED,
        WITHOUT_GROVE,
        COLOUR_BY_GROVE,
        FONT,
        SIZE,
        LIGATURES,
        THEME,
        CURSOR_SHAPE,
        CURSOR_BLINK,
        MARKS,
        NOTIFY,
        NOTIFY_AFTER,
        SCROLLBACK,
    ];
    /// Terminal's configuration area.
    pub static SCHEMA: Schema = Schema::new(Area::new("apps/terminal"), &KEYS);
}

/// `~/.config/alder/apps/welcome.toml`.
pub mod welcome {
    use crate::{Area, Fallback, Key, Kind, Schema};

    /// `~/.config/alder/apps/welcome.toml`: the one thing Welcome remembers.
    pub static SHOW_AT_SIGN_IN: Key = Key {
        path: "show_at_sign_in",
        kind: Kind::Bool,
        fallback: Fallback::Bool(true),
        description: "Open Welcome when I sign in. The switch at the foot of the window.",
        earlier: &[],
    };
    static KEYS: [Key; 1] = [SHOW_AT_SIGN_IN];
    /// Welcome's configuration area.
    pub static SCHEMA: Schema = Schema::new(Area::new("apps/welcome"), &KEYS);
}

/// Every app area, in the order the reference page lists them.
pub fn all() -> [&'static Schema; 4] {
    [
        &editor::SCHEMA,
        &files::FILES,
        &terminal::SCHEMA,
        &welcome::SCHEMA,
    ]
}
