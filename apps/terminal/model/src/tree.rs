use crate::{Axis, Divider, DividerId, PaneId, Session, Share};

/// A tab has one session or two nonempty subtrees, never an empty split.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tree {
    /// A shell session.
    Pane(Session),
    /// Two panes or groups, in display order.
    Split(Divider, Box<Tree>, Box<Tree>),
}

impl Tree {
    /// The first pane in display order.
    pub fn first(&self) -> &Session {
        match self {
            Self::Pane(s) => s,
            Self::Split(_, a, _) => a.first(),
        }
    }

    pub(crate) fn any_running(&self) -> bool {
        match self {
            Self::Pane(s) => s.running,
            Self::Split(_, a, b) => a.any_running() || b.any_running(),
        }
    }

    /// A session by its stable identity.
    pub fn get(&self, id: PaneId) -> Option<&Session> {
        match self {
            Self::Pane(s) => (s.id == id).then_some(s),
            Self::Split(_, a, b) => a.get(id).or_else(|| b.get(id)),
        }
    }

    pub(crate) fn get_mut(&mut self, id: PaneId) -> Option<&mut Session> {
        match self {
            Self::Pane(s) => (s.id == id).then_some(s),
            Self::Split(_, a, b) => a.get_mut(id).or_else(|| b.get_mut(id)),
        }
    }

    pub(crate) fn split(&mut self, id: PaneId, axis: Axis, session: Session) {
        match self {
            Self::Pane(s) if s.id == id => {
                *self = Self::Split(
                    Divider {
                        axis,
                        id: DividerId(session.id),
                        share: Share::HALF,
                    },
                    Box::new(Self::Pane(s.clone())),
                    Box::new(Self::Pane(session)),
                );
            }
            Self::Pane(_) => (),
            Self::Split(_, a, b) => {
                if a.get(id).is_some() {
                    a.split(id, axis, session);
                } else {
                    b.split(id, axis, session);
                }
            }
        }
    }

    fn last(&self) -> &Session {
        match self {
            Self::Pane(s) => s,
            Self::Split(_, _, b) => b.last(),
        }
    }

    /// Remove a known leaf. Only the split that collapses chooses a neighbour;
    /// ancestors carry it up unchanged. `None` means the tab is empty.
    pub(crate) fn without(self, id: PaneId) -> Option<(Self, PaneId)> {
        let Self::Split(divider, a, b) = self else {
            return None;
        };
        if a.get(id).is_some() {
            Some(match a.without(id) {
                Some((left, next)) => (Self::Split(divider, Box::new(left), b), next),
                None => {
                    let next = b.first().id;
                    (*b, next)
                }
            })
        } else {
            Some(match b.without(id) {
                Some((right, next)) => (Self::Split(divider, a, Box::new(right)), next),
                None => {
                    let next = a.last().id;
                    (*a, next)
                }
            })
        }
    }
}
