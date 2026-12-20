//! TM10: a question belongs to one close, not to today's selection or to a
//! reusable set of panes. Foreground observations are valid for one step only.
use super::{Command, PaneId, Session, State, TabId, Target, Tree};
use alder_view::{Action, ActionId, Confirm, Emphasis, Label, Text, ViewError};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

/// Evidence supplied by the session backend. Neither output nor a shell mark
/// establishes idleness.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Foreground {
    /// No work at risk.
    Idle,
    /// A foreground command is running.
    Busy,
    /// A distinct foreground group, not necessarily a single command. The
    /// opaque ID is for comparing observations only, never for display.
    Group(std::num::NonZeroI32),
    /// The backend cannot tell.
    #[default]
    Unknown,
}

/// Identifies just one question in this window, even on a repeated close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloseId(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    Pane(PaneId),
    Tab(TabId),
    Window,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Question {
    id: CloseId,
    scope: Scope,
    // None means a waiting pane: it has no child yet, not even a spawning one.
    panes: Vec<(PaneId, Option<Foreground>)>,
    view: Confirm,
}

impl Tree {
    fn sessions<'a>(&'a self, sessions: &mut Vec<&'a Session>) {
        match self {
            Tree::Pane(s) => sessions.push(s),
            Tree::Split(_, a, b) => {
                a.sessions(sessions);
                b.sessions(sessions);
            }
        }
    }
}

impl Scope {
    fn sessions(self, state: &State) -> Vec<&Session> {
        let mut sessions = Vec::new();
        match self {
            Self::Pane(id) => sessions.extend(state.tabs.values().find_map(|tab| tab.root.get(id))),
            Self::Tab(id) => {
                if let Some(tree) = state.tree(id) {
                    tree.sessions(&mut sessions);
                }
            }
            Self::Window => {
                for tab in state.tabs.values() {
                    tab.root.sessions(&mut sessions);
                }
            }
        }
        sessions
    }

    fn dialog(self, risks: &[(&Target, Foreground)]) -> Result<Confirm, ViewError> {
        let title = match self {
            Self::Pane(_) => "Close this pane?",
            Self::Tab(_) => "Close this tab?",
            Self::Window => "Close this window?",
        };
        let mut places: Vec<_> = risks
            .iter()
            .map(|(target, _)| match target {
                Target::Host => "Alder (system)",
                Target::Grove { name, .. } => name.as_str(),
            })
            .collect();
        places.sort_unstable();
        places.dedup();
        let places = match places.split_last() {
            Some((last, others)) if !others.is_empty() => {
                format!("{} and {last}", others.join(", "))
            }
            _ => places.join(""),
        };
        let body = if risks.iter().any(|(_, job)| *job == Foreground::Unknown) {
            format!("Work may still be running in {places}. Closing could stop it.")
        } else if risks
            .iter()
            .any(|(_, job)| matches!(job, Foreground::Group(_)))
        {
            format!("Closing could stop foreground work in {places}.")
        } else {
            let count = risks.len();
            let noun = if count == 1 { "command" } else { "commands" };
            format!("Closing could stop {count} running {noun} in {places}.")
        };
        Confirm::new(
            Text::new(title),
            Text::new(body),
            Action::new(
                ActionId::new("close")?,
                Text::new("Close"),
                Label::new("Close")?,
            )
            .with_emphasis(Emphasis::Danger),
            Action::new(
                ActionId::new("cancel")?,
                Text::new("Cancel"),
                Label::new("Cancel")?,
            ),
        )
    }
}

fn observation(
    session: &Session,
    jobs: &BTreeMap<PaneId, Foreground>,
) -> (PaneId, Option<Foreground>) {
    (
        session.id,
        session.waiting.is_none().then(|| {
            // A command that has ended leaves nothing to stop.
            if session.run.is_some_and(|run| run.exit.is_some()) {
                Foreground::Idle
            } else {
                jobs.get(&session.id).copied().unwrap_or_default()
            }
        }),
    )
}

impl State {
    /// The current modal, if any. Only its own affirmative action can commit it.
    pub fn close_question(&self) -> Option<(CloseId, &Confirm)> {
        self.question.as_ref().map(|q| (q.id, &q.view))
    }

    pub(super) fn invalidate_close(&mut self, previous: Option<PaneId>) {
        if let Some(q) = &self.question
            && (previous != self.focused()
                || !q
                    .scope
                    .sessions(self)
                    .iter()
                    .map(|s| (s.id, s.waiting.is_none()))
                    .eq(q.panes.iter().map(|(id, job)| (*id, job.is_some()))))
        {
            self.question = None;
        }
    }

    pub(super) fn request_close(
        &mut self,
        scope: Scope,
        jobs: &BTreeMap<PaneId, Foreground>,
    ) -> Command {
        self.question = None;
        let sessions = scope.sessions(self);
        let mut risks = Vec::new();
        let mut panes = Vec::new();
        for session in sessions {
            let (id, job) = observation(session, jobs);
            panes.push((id, job));
            if let Some(job) = job
                && job != Foreground::Idle
            {
                risks.push((&session.target, job));
            }
        }
        if risks.is_empty() {
            return self.commit_close(scope);
        }
        let Ok(view) = scope.dialog(&risks) else {
            return Command::Notice(Text::new("Cannot show close confirmation"));
        };
        let Some(next) = self.close_sequence.checked_add(1) else {
            return Command::IdExhausted;
        };
        self.close_sequence = next;
        self.question = Some(Question {
            id: CloseId(next),
            scope,
            panes,
            view,
        });
        Command::None
    }

    pub(super) fn answer_close(
        &mut self,
        id: CloseId,
        action: ActionId,
        jobs: &BTreeMap<PaneId, Foreground>,
    ) -> Command {
        if self.question.as_ref().is_none_or(|q| q.id != id) {
            return Command::None;
        }
        if let Some(q) = self.question.take()
            && q.view.confirm().id == action
            && q.scope
                .sessions(self)
                .iter()
                .map(|s| observation(s, jobs))
                .eq(q.panes)
        {
            return self.commit_close(q.scope);
        }
        Command::None
    }

    fn commit_close(&mut self, scope: Scope) -> Command {
        match scope {
            Scope::Pane(id) => self.remove_pane(id),
            Scope::Tab(id) if self.tabs.remove(&id).is_some() => self.after_close(id),
            Scope::Tab(_) => Command::None,
            Scope::Window => {
                self.tabs.clear();
                self.active = None;
                Command::CloseWindow
            }
        }
    }
}
