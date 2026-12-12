use crate::{Action, IconName, Text, Tone};

/// What a surface says when it has nothing to show, and what the user can do about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmptyState {
    /// The large symbolic icon.
    pub icon: IconName,
    /// The headline.
    pub title: Text,
    /// An explanation.
    pub body: Option<Text>,
    /// What to do next, most important first.
    pub actions: Vec<Action>,
}

/// A line across the top of a surface that says something is wrong or changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banner {
    /// The role: `Info` for "changed on disk", `Danger` for "Groves isn't running".
    pub tone: Tone,
    /// The symbolic icon in the tinted square before the words.
    pub icon: Option<IconName>,
    /// The headline.
    pub title: Text,
    /// The rest of the sentence.
    pub detail: Option<Text>,
    /// What the user can do, most important first.
    pub actions: Vec<Action>,
}

/// A brief message that goes away by itself. Its undo, if any, is the only thing in it
/// the user can focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    /// What happened.
    pub text: Text,
    /// The role.
    pub tone: Tone,
    /// Takes it back.
    pub undo: Option<Action>,
}
