//! New-tab choices are named, not indices into a filtered or refreshed list.
use crate::{Command, Event, GroveInfo, GroveName, GroveState, Placement, State, Target};
use alder_view::{Text, Tone};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Selection {
    Automatic,
    Explicit(Option<crate::TabId>),
}

/// A key in the window command table. Zero belongs to the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    /// The new-tab command.
    Default,
    /// A position in the unfiltered menu, from one to nine.
    Number(u8),
    /// Alder (system).
    Host,
}

/// One grove and its presentation in the unfiltered menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuGrove {
    /// The row returned by Groves.
    pub info: GroveInfo,
    /// The same identity and tile that the tab will use.
    pub target: Target,
    /// Only the first nine positions have direct keys.
    pub key: Option<MenuKey>,
    /// Only the mockup provides distribution names, not the current port.
    pub distribution: Option<Text>,
}

impl MenuGrove {
    /// Grove names are lower-case ASCII.
    pub fn matches(&self, query: &str) -> bool {
        self.info
            .name
            .as_str()
            .contains(&query.trim().to_ascii_lowercase())
    }

    /// A stopped grove starts when chosen; do not say so for any other state.
    pub fn status(&self) -> (Tone, Text) {
        self.status_for(crate::settings::WhenStopped::Start)
    }

    /// Status pill text accounting for `tabs.when-stopped`.
    pub fn status_for(&self, when_stopped: crate::settings::WhenStopped) -> (Tone, Text) {
        match &self.info.state {
            GroveState::Stopped => (
                Tone::Neutral,
                Text::new(match when_stopped {
                    crate::settings::WhenStopped::Start => "stopped, starts on open",
                    crate::settings::WhenStopped::Ask => "stopped",
                }),
            ),
            GroveState::Running => (Tone::Ok, Text::new("running")),
            GroveState::Creating | GroveState::Updating => {
                (Tone::Info, Text::new(self.info.state.word()))
            }
            GroveState::Error | GroveState::Deleting | GroveState::ImageMissing => {
                (Tone::Warn, Text::new(self.info.state.word()))
            }
            GroveState::Other(_) => (Tone::Neutral, Text::new("unknown state")),
        }
    }
}

pub(super) fn ordered(rows: Vec<GroveInfo>) -> Vec<MenuGrove> {
    // Match Groves::default_grove even for duplicate names or conflicting flags.
    let mut default = None;
    let mut others = BTreeMap::new();
    for mut row in rows {
        if row.is_default && default.is_none() {
            default = Some(row);
        } else {
            row.is_default = false;
            others.entry(row.name.clone()).or_insert(row);
        }
    }
    if let Some(first) = &default {
        others.remove(&first.name);
    }
    default
        .into_iter()
        .chain(others.into_values())
        .enumerate()
        .filter_map(|(index, info)| {
            let target = Target::from_info(&info)?;
            let key = if info.is_default {
                Some(MenuKey::Default)
            } else {
                index
                    .checked_add(1)
                    .and_then(|i| u8::try_from(i).ok())
                    .filter(|i| *i <= 9)
                    .map(MenuKey::Number)
            };
            Some(MenuGrove {
                info,
                target,
                key,
                distribution: None,
            })
        })
        .collect()
}

impl State {
    /// Grove rows in menu order. New grove and the host follow this section.
    pub fn menu(&self) -> &[MenuGrove] {
        &self.groves
    }

    /// Resolve a position against the unfiltered snapshot, not the visible subset.
    pub fn menu_choice(&self, key: MenuKey) -> Option<Event> {
        match key {
            MenuKey::Host => Some(Event::ChooseHost),
            MenuKey::Default => Some(Event::NewDefaultTab),
            MenuKey::Number(_) => self
                .groves
                .iter()
                .find(|row| row.key == Some(key))
                .map(|row| Event::ChooseGrove(row.info.name.clone())),
        }
    }

    pub(super) fn choose(
        &mut self,
        name: GroveName,
        place: Placement,
        rows: Vec<GroveInfo>,
    ) -> Command {
        if let Placement::Split(pane, _) = place
            && self.focused() != Some(pane)
        {
            return Command::None;
        }
        let asked = self.asked.take().filter(|(asked, _)| *asked == name);
        let Some(row) = ordered(rows).into_iter().find(|row| row.info.name == name) else {
            return Command::Notice(Text::new(format!("Grove {name} is no longer available")));
        };
        // Entry starts in the grove's home, or in its Projects folder when it has one: a
        // request for either is what happens, and only another folder goes unused.
        let unused = asked.is_some_and(|(_, folder)| {
            folder != row.info.home && folder != row.info.home.join("Projects")
        });
        let command = self.open_grove(row.info, Some(place));
        if unused && matches!(command, Command::Start(..) | Command::WatchGrove(..)) {
            self.said = Some(Text::new(format!(
                "The folder was not used: {name} opens at its own start"
            )));
        }
        command
    }

    pub(super) fn open_host(&mut self, folder: Option<PathBuf>) -> Command {
        let command = self.explicit_tab(Target::Host);
        match (command, folder) {
            (Command::Start(id, _), Some(folder)) => {
                if let Some(session) = self.session_mut(id) {
                    session.directory = Some(folder.clone());
                }
                Command::StartAt(id, folder)
            }
            (command, _) => command,
        }
    }

    pub(super) fn explicit_tab(&mut self, target: Target) -> Command {
        let previous = self.active;
        let command = self.event(Event::NewTab(target));
        if let Command::Start(id, _) = command
            && let Some(session) = self.session_mut(id)
        {
            session.selection = Selection::Explicit(previous);
        }
        command
    }
}
