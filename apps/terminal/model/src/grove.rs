//! New tabs use Groves' answer, not a default inferred from tab or list order.
use super::{Command, Event, GroveInfo, GroveState, PaneId, PortError, Session, State, Target};
use alder_view::{Dye, Monogram};
use groves_core::curated::Tile;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wait {
    Watching,
    StartRequested,
}

impl State {
    pub(super) fn open_default(&mut self, answer: Result<Option<GroveInfo>, PortError>) -> Command {
        let Ok(Some(info)) = answer else {
            return self.event(Event::NewTab(Target::Host));
        };
        let watch = match info.state {
            GroveState::Running | GroveState::Updating | GroveState::Other(_) => false,
            GroveState::Creating | GroveState::Stopped => true,
            GroveState::Deleting | GroveState::ImageMissing | GroveState::Error => {
                return self.event(Event::NewTab(Target::Host));
            }
        };
        let dye = match info.dye {
            Tile::Ochre => Dye::Ochre,
            Tile::Fen => Dye::Fen,
            Tile::Slate => Dye::Slate,
            Tile::Clay => Dye::Clay,
            Tile::Moss => Dye::Moss,
            Tile::Heather => Dye::Heather,
        };
        let Ok(monogram) = Monogram::new(info.monogram) else {
            return self.event(Event::NewTab(Target::Host));
        };
        let target = Target::Grove {
            name: info.name.clone(),
            monogram,
            dye,
        };
        let command = self.event(Event::NewTab(target));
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
        if matches!(self.session_mut(id).map(|s| &s.target), Some(Target::Host)) {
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
