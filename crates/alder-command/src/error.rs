use core::fmt;

use alder_view::ViewError;

use crate::{Chord, CommandId, Context};

/// Why a chord string was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChordError {
    /// The string was empty.
    Empty,
    /// There were modifiers but no key after them.
    NoKey,
    /// A part is not a modifier or a key this crate knows.
    UnknownKey(String),
    /// A modifier was written twice.
    DuplicateModifier(String),
    /// A part before the last is not a modifier (`Ctrl+P+Shift`).
    NotAModifier(String),
}

impl fmt::Display for ChordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("a chord must not be empty"),
            Self::NoKey => f.write_str("a chord needs a key after its modifiers"),
            Self::UnknownKey(k) => write!(f, "'{k}' is not a key"),
            Self::DuplicateModifier(m) => write!(f, "modifier '{m}' is written twice"),
            Self::NotAModifier(m) => write!(
                f,
                "'{m}' is not a modifier, and only the last part is the key"
            ),
        }
    }
}

impl core::error::Error for ChordError {}

/// Why a command, a table, a keymap or a command file was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandError {
    /// A [`CommandId`] was not non-empty lower-case ASCII, digits, `.`, `-` or `_`.
    BadCommandId,
    /// A [`Context`] was not non-empty lower-case ASCII, digits or `-`.
    BadContext,
    /// A command's title was empty or blank.
    EmptyTitle,
    /// An app id was empty.
    EmptyApp,
    /// A chord string was refused.
    BadChord(ChordError),
    /// Two commands of one table share an id.
    DuplicateCommand(CommandId),
    /// Two enabled commands of one context are bound to the same chord.
    Ambiguous {
        /// The context.
        context: Context,
        /// The shared chord.
        chord: Chord,
        /// One command.
        first: CommandId,
        /// The other.
        second: CommandId,
    },
    /// A command id the table does not have.
    UnknownCommand(CommandId),
    /// An override would make `chord` ambiguous in `context`.
    InTheWay {
        /// The command being rebound.
        command: CommandId,
        /// The chord asked for.
        chord: Chord,
        /// The context both are in.
        context: Context,
        /// The enabled command that already answers the chord.
        in_the_way: CommandId,
    },
    /// A view type refused a value built from this command.
    View(ViewError),
    /// The command file is not in the documented shape; says where.
    Shape(String),
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadCommandId => {
                f.write_str("a command id is lower-case ASCII, digits, '.', '-' or '_'")
            }
            Self::BadContext => f.write_str("a context is lower-case ASCII, digits or '-'"),
            Self::EmptyTitle => f.write_str("a command needs a title"),
            Self::EmptyApp => f.write_str("a command table needs an app id"),
            Self::BadChord(e) => write!(f, "{e}"),
            Self::DuplicateCommand(id) => write!(f, "command '{}' appears twice", id.as_str()),
            Self::Ambiguous {
                context,
                chord,
                first,
                second,
            } => write!(
                f,
                "'{}' and '{}' both answer {} in '{}'",
                first.as_str(),
                second.as_str(),
                chord,
                context.as_str()
            ),
            Self::UnknownCommand(id) => write!(f, "no command '{}'", id.as_str()),
            Self::InTheWay {
                command,
                chord,
                context,
                in_the_way,
            } => write!(
                f,
                "{} for '{}' is already '{}' in '{}'",
                chord,
                command.as_str(),
                in_the_way.as_str(),
                context.as_str()
            ),
            Self::View(e) => write!(f, "{e}"),
            Self::Shape(what) => write!(f, "command file: {what}"),
        }
    }
}

impl core::error::Error for CommandError {}

impl From<ChordError> for CommandError {
    fn from(e: ChordError) -> Self {
        Self::BadChord(e)
    }
}

impl From<ViewError> for CommandError {
    fn from(e: ViewError) -> Self {
        Self::View(e)
    }
}
