//! Only the foreground tab owns a listing and a watch. Park just navigation
//! and identities; on return, re-list before restoring anything actionable.
use std::collections::BTreeSet;

use crate::{Command, EntryKey, Listing, Name, Path, Sort, State, ViewMode};
use alder_view::{IconName, Lead, Text, ViewError};

/// Monotonic within the window. Neither a tab position nor a folder name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct TabId(u64);

/// The first visible entry and the fraction of its row above the viewport.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScrollAnchor {
    /// Stable across inserts and removals before the visible row.
    pub entry: EntryKey,
    /// Fraction above the viewport, independent of GTK row height.
    pub fraction: alder_view::Permille,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tab {
    pub id: TabId,
    pub current: Option<Path>,
    pub back: Vec<Path>,
    pub forward: Vec<Path>,
    pub mode: ViewMode,
    pub sort: Sort,
    pub anchor: Option<ScrollAnchor>,
    pub restore: BTreeSet<EntryKey>,
    pub project: bool,
    /// Names the door asked to select, applied once to the next matching listing.
    pub reveal: Vec<Name>,
}

/// One header target. The whole path disambiguates repeated titles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabView {
    /// Identity for both focus and close.
    pub id: TabId,
    /// Full location, also used in the tooltip.
    pub path: Path,
    /// Short location name.
    pub title: Text,
    /// The place's glyph or the grove's tile.
    pub lead: Lead,
}

impl State {
    /// The tab that owns every current request.
    pub fn active_tab(&self) -> TabId {
        self.tab.id
    }

    /// Last remembered viewport, only usable against a matching listing.
    pub fn scroll_anchor(&self) -> Option<&ScrollAnchor> {
        self.tab.anchor.as_ref()
    }

    pub(crate) fn new_tab(&mut self, path: Path) -> Command {
        if self.current().is_none() {
            return self.go_to(path);
        }
        let Some(next) = self.last_tab.0.checked_add(1) else {
            return Command::None;
        };
        self.last_tab = TabId(next);
        self.switch(
            Tab {
                id: self.last_tab,
                current: Some(path),
                ..Tab::default()
            },
            true,
        )
    }

    /// One tab per folder the door names. The first becomes the foreground tab; the rest are
    /// parked with their names pending, and list when focused.
    pub(crate) fn open_door(&mut self, door: &alder_apps::door::FilesDoor) -> Command {
        let mut requests = crate::show::plan(door).requests.into_iter();
        let Some(first) = requests.next() else {
            return Command::None;
        };
        let command = self.new_tab(first.folder);
        self.tab.reveal = first.names;
        for request in requests {
            let Some(next) = self.last_tab.0.checked_add(1) else {
                break;
            };
            self.last_tab = TabId(next);
            self.parked.insert(
                self.last_tab,
                Tab {
                    id: self.last_tab,
                    current: Some(request.folder),
                    reveal: request.names,
                    ..Tab::default()
                },
            );
        }
        command
    }

    /// Select what the door named in the listing that just arrived, and scroll to the first.
    /// Only the foreground tab's own, current listing gets here, so a name is never matched
    /// against another folder; a name that is not listed is simply not selected.
    pub(crate) fn reveal(&mut self) {
        let names = std::mem::take(&mut self.tab.reveal);
        if names.is_empty() {
            return;
        }
        let keys: Vec<EntryKey> = self
            .entries()
            .iter()
            .filter(|item| names.contains(&item.entry.name))
            .map(crate::Item::key)
            .collect();
        let Some(first) = keys.first().cloned() else {
            return;
        };
        self.selection = keys.into_iter().collect();
        self.tab.anchor = Some(ScrollAnchor {
            entry: first,
            fraction: alder_view::Permille::ZERO,
        });
    }

    pub(crate) fn focus_tab(&mut self, id: TabId) -> Command {
        match self.parked.remove(&id) {
            Some(tab) => self.switch(tab, true),
            None => Command::None,
        }
    }

    pub(crate) fn neighbour(&self, forward: bool) -> Option<TabId> {
        let id = self.active_tab();
        if forward {
            self.parked
                .keys()
                .find(|&&k| k > id)
                .or_else(|| self.parked.keys().next())
                .copied()
        } else {
            self.parked
                .keys()
                .rfind(|&&k| k < id)
                .or_else(|| self.parked.keys().next_back())
                .copied()
        }
    }

    pub(crate) fn close_tab(&mut self, id: TabId) -> Command {
        if id != self.active_tab() {
            return if self.parked.remove(&id).is_some() {
                Command::Redraw
            } else {
                Command::None
            };
        }
        let next = self
            .parked
            .keys()
            .find(|&&k| k > id)
            .copied()
            .and_then(|k| self.parked.remove(&k))
            .or_else(|| self.parked.pop_last().map(|(_, tab)| tab));
        if let Some(tab) = next {
            self.switch(tab, false)
        } else {
            *self = Self {
                closed: true,
                ..Self::default()
            };
            Command::CloseWindow
        }
    }

    fn switch(&mut self, tab: Tab, park: bool) -> Command {
        let mut old = std::mem::replace(&mut self.tab, tab);
        if park && old.current.is_some() {
            // A second switch can precede the first reply. Do not overwrite
            // the saved keys with the empty loading view in that case.
            old.restore.append(&mut self.selection);
            self.parked.insert(old.id, old);
        }
        self.selection.clear();
        self.listing = Listing::default();
        self.reload()
    }

    pub(crate) fn title(&self, path: &Path) -> Text {
        Text::new(if self.places.home.as_ref() == Some(path) {
            "Home"
        } else {
            path.name().map_or("/", |name| name.as_str())
        })
    }

    pub(crate) fn tab_views(&self) -> Result<Vec<TabView>, ViewError> {
        let mut tabs = Vec::new();
        for tab in self.parked.values().chain(std::iter::once(&self.tab)) {
            let Some(path) = &tab.current else { continue };
            let lead = if let Some(grove) = self
                .places
                .groves
                .iter()
                .flatten()
                .find(|g| &g.home == path)
            {
                Lead::Grove(grove.monogram, grove.dye)
            } else {
                let icon = if self.places.home.as_ref() == Some(path) {
                    "house"
                } else if tab.project {
                    "folder-git-2"
                } else if path.parent().as_ref() == self.places.home.as_ref()
                    && path.name().is_some_and(|n| n.as_str() == "Downloads")
                {
                    "download"
                } else {
                    "folder"
                };
                Lead::Icon(IconName::new(icon)?)
            };
            tabs.push(TabView {
                id: tab.id,
                path: path.clone(),
                title: self.title(path),
                lead,
            });
        }
        tabs.sort_by_key(|tab| tab.id);
        Ok(tabs)
    }
}
