use crate::{Action, Label, Text, ViewError};

/// A question with two answers: the confirm button and the cancel button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    title: Text,
    body: Text,
    confirm: Action,
    cancel: Action,
}

impl Confirm {
    /// Refuses the same [`ActionId`](crate::ActionId) on both buttons with
    /// [`ViewError::SameAction`]. Give `confirm` [`Emphasis::Danger`](crate::Emphasis)
    /// when it destroys something.
    pub fn new(
        title: Text,
        body: Text,
        confirm: Action,
        cancel: Action,
    ) -> Result<Self, ViewError> {
        if confirm.id == cancel.id {
            return Err(ViewError::SameAction);
        }
        Ok(Self {
            title,
            body,
            confirm,
            cancel,
        })
    }

    /// The headline.
    pub fn title(&self) -> &Text {
        &self.title
    }

    /// The explanation.
    pub fn body(&self) -> &Text {
        &self.body
    }

    /// The button that goes ahead.
    pub fn confirm(&self) -> &Action {
        &self.confirm
    }

    /// The button that stops.
    pub fn cancel(&self) -> &Action {
        &self.cancel
    }
}

/// One of the two files in a conflict: which it is and what the user needs to compare.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Side {
    /// "Already here", "Copying".
    pub heading: Text,
    /// "2.4 MB, changed 3 Nov".
    pub detail: Text,
}

/// Two things want the same name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    title: Text,
    existing: Side,
    incoming: Side,
    choices: Vec<Action>,
    apply_to_rest: Option<Label>,
}

impl Conflict {
    /// Refuses an empty `choices` with [`ViewError::NoChoices`]. `apply_to_rest` is the
    /// label of the "do this for the others" checkbox, if there are others.
    pub fn new(
        title: Text,
        existing: Side,
        incoming: Side,
        choices: Vec<Action>,
        apply_to_rest: Option<Label>,
    ) -> Result<Self, ViewError> {
        if choices.is_empty() {
            return Err(ViewError::NoChoices);
        }
        Ok(Self {
            title,
            existing,
            incoming,
            choices,
            apply_to_rest,
        })
    }

    /// The headline ("IMG_4821.HEIC already exists").
    pub fn title(&self) -> &Text {
        &self.title
    }

    /// The one that was there.
    pub fn existing(&self) -> &Side {
        &self.existing
    }

    /// The one that arrives.
    pub fn incoming(&self) -> &Side {
        &self.incoming
    }

    /// The ways to resolve it, most important first. Never empty.
    pub fn choices(&self) -> &[Action] {
        &self.choices
    }

    /// The label of the "apply to the rest" checkbox, if it is offered.
    pub fn apply_to_rest(&self) -> Option<&Label> {
        self.apply_to_rest.as_ref()
    }
}
