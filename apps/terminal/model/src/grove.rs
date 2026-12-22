//! New tabs use Groves' answer, not a default inferred from tab or list order.
use super::{
    Command, Event, Exit, GroveInfo, GroveState, PaneId, Placement, PortError, Session, State,
    Target,
};
use crate::menu::Selection;
use alder_view::{Dye, Monogram, Text};
use groves_core::curated::Tile;

#[cfg(test)]
mod door_tests;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wait {
    Watching,
    StartRequested,
}

impl Target {
    pub(super) fn from_info(info: &GroveInfo) -> Option<Self> {
        let dye = match info.dye {
            Tile::Ochre => Dye::Ochre,
            Tile::Fen => Dye::Fen,
            Tile::Slate => Dye::Slate,
            Tile::Clay => Dye::Clay,
            Tile::Moss => Dye::Moss,
            Tile::Heather => Dye::Heather,
        };
        Some(Self::Grove {
            name: info.name.clone(),
            monogram: Monogram::new(info.monogram).ok()?,
            dye,
        })
    }
}

impl State {
    pub(super) fn open_default(&mut self, answer: Result<Option<GroveInfo>, PortError>) -> Command {
        let Ok(Some(info)) = answer else {
            return self.event(Event::NewTab(Target::Host));
        };
        self.open_grove(info, None)
    }

    pub(super) fn open_grove(&mut self, info: GroveInfo, explicit: Option<Placement>) -> Command {
        let unavailable = |state: &mut Self| {
            if explicit.is_some() {
                Command::Notice(Text::new(format!("Cannot open grove {}", info.name)))
            } else {
                state.event(Event::NewTab(Target::Host))
            }
        };
        let watch = match info.state {
            GroveState::Running | GroveState::Updating | GroveState::Other(_) => false,
            GroveState::Creating | GroveState::Stopped => true,
            GroveState::Deleting | GroveState::ImageMissing | GroveState::Error => {
                return unavailable(self);
            }
        };
        let Some(target) = Target::from_info(&info) else {
            return unavailable(self);
        };
        let command = match explicit {
            Some(Placement::Split(pane, axis)) => self.event(Event::Split { pane, axis, target }),
            Some(Placement::Tab) => self.explicit_tab(target),
            None => self.event(Event::NewTab(target)),
        };
        if watch
            && let Command::Start(id, _) = command
            && let Some(session) = self.session_mut(id)
        {
            session.waiting = Some(Wait::Watching);
            return Command::WatchGrove(id, info.name);
        }
        command
    }

    pub(super) fn grove_status(
        &mut self,
        id: PaneId,
        status: Option<GroveState>,
        deadline: bool,
    ) -> Command {
        let Some(session) = self.session_mut(id).filter(|s| s.waiting.is_some()) else {
            return Command::None;
        };
        match status {
            Some(GroveState::Running | GroveState::Updating) => {
                session.waiting = None;
                Command::Start(id, session.target.clone())
            }
            _ if deadline => self.spawn_failed(id),
            Some(GroveState::Stopped) if session.waiting == Some(Wait::Watching) => {
                session.waiting = Some(Wait::StartRequested);
                Command::StartGrove(id)
            }
            // A future word preserves an initial default, but isn't proof of readiness.
            Some(GroveState::Creating | GroveState::Stopped | GroveState::Other(_)) => {
                Command::None
            }
            Some(GroveState::Deleting | GroveState::ImageMissing | GroveState::Error) | None => {
                self.spawn_failed(id)
            }
        }
    }

    pub(super) fn spawn_failed(&mut self, id: PaneId) -> Command {
        let Some(owner) = self.owner(id) else {
            return Command::None;
        };
        let Some(session) = self.session_mut(id) else {
            return Command::None;
        };
        // A command from the command line stays, so the person can read why it did not run.
        if let Some(run) = session.run.as_mut() {
            run.exit.get_or_insert(Exit::NotStarted);
            session.running = false;
            return Command::None;
        }
        if let Selection::Explicit(previous) = session.selection {
            let message = match &session.target {
                Target::Host => Text::new("Cannot open Alder (system)"),
                Target::Grove { name, .. } => Text::new(format!("Cannot open grove {name}")),
            };
            // A tab another app asked for can be the window's only one. Closing the window
            // with it would leave nothing to read, so the window stays and says why.
            if previous.is_none() && self.tabs.len() == 1 && !self.is_split() {
                self.tabs.clear();
                self.active = None;
                return Command::Notice(message);
            }
            // Restore before removing the failed tab so an unrelated neighbour
            // is not visited (and its unread output acknowledged) on the way.
            // The original launch may have gained a sibling while waiting.
            // In that case the tab stays open and normal pane promotion applies.
            if self.active == Some(owner)
                && !self.is_split()
                && let Some(previous) = previous
            {
                self.activate(previous);
            }
            if self.event(Event::SessionExited(id)) == Command::CloseWindow {
                return Command::CloseWindow;
            }
            return Command::Notice(message);
        }
        if matches!(session.target, Target::Host) {
            return self.event(Event::SessionExited(id));
        }
        // Keep the tab (including its position and selection), but never let a
        // late report from a failed grove launch reach the replacement shell.
        let Some(next) = self.fresh() else {
            return Command::IdExhausted;
        };
        let Some(tab) = self.tabs.get_mut(&owner) else {
            return Command::None;
        };
        let Some(session) = tab.root.get_mut(id) else {
            return Command::None;
        };
        *session = Session::new(next, Target::Host);
        if tab.selected == id {
            tab.selected = next;
        }
        Command::Start(next, Target::Host)
    }
}
