//! Terminal's toolkit-free window model. Only the driver starts a session; the reducer
//! knows a target by its supplied identity and presentation, not how to reach it.

pub mod blocks;
mod close;
mod command;
pub mod commands;
pub mod env_forward;
pub mod settings;
use close::Scope;
pub use close::{CloseId, Foreground};
use command::Run;
pub use command::{CommandError, Exit, HostCommand};
pub mod fixtures;
mod grove;
pub use grove::StartId;
pub mod links;
mod menu;
pub mod paths;
pub use menu::{MenuGrove, MenuKey};
mod splits;
pub use splits::{Direction, Divider, DividerId, Placement, Share};
mod tree;
mod view;
use alder_view::{Dye, Monogram, Text};
use groves_core::kernel::GroveName;
use groves_core::port::{GroveInfo, GroveState, PortError};
use std::collections::BTreeMap;
use std::path::PathBuf;
pub use tree::Tree;
pub use view::{PaneView, TabView, WindowView, view};

/// Stable within this window, including across closes and delayed backend events.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PaneId(u64);
/// Stable even after the original pane closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TabId(PaneId);

/// The host, or an opaque grove supplied with its display details.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Alder (system).
    Host,
    /// A named grove. No host path or command is derived here.
    Grove {
        /// Name supplied by Groves.
        name: GroveName,
        /// Grove monogram.
        monogram: Monogram,
        /// Token for the grove's colour.
        dye: Dye,
    },
}

/// The way two panes share their space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Left and right.
    Horizontal,
    /// Top and bottom.
    Vertical,
}

/// Activity across all the sessions of a tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Activity {
    /// No mark.
    #[default]
    Quiet,
    /// Activity dot.
    Running,
    /// Output arrived while the tab was hidden.
    Unseen,
    /// Completed in the background; cleared when the tab is visited.
    Finished,
}

/// What the session backend has reported about a leaf.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// Stable handle used by backend events.
    pub id: PaneId,
    /// Where this session runs.
    pub target: Target,
    /// Last reported title.
    pub title: Text,
    /// Last reported directory, in the target's namespace.
    pub directory: Option<PathBuf>,
    /// Waiting for Groves, before a child can receive input.
    waiting: Option<grove::Wait>,
    selection: menu::Selection,
    /// A command started in this pane and has not finished yet.
    pub running: bool,
    phase: blocks::Phase,
    /// Started from the command line (#758): kept, with its status, after the child ends.
    run: Option<Run>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Tab {
    root: Tree,
    selected: PaneId,
    unseen_output: bool,
    unseen_finish: bool,
}

impl Tab {
    fn activity(&self) -> Activity {
        if self.root.any_running() {
            Activity::Running
        } else if self.unseen_finish {
            Activity::Finished
        } else if self.unseen_output {
            Activity::Unseen
        } else {
            Activity::Quiet
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Prefs {
    when_stopped: settings::WhenStopped,
    without_grove: settings::WithoutGrove,
    colour_by_grove: bool,
    marks: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            when_stopped: settings::WhenStopped::Start,
            without_grove: settings::WithoutGrove::Host,
            colour_by_grove: true,
            marks: true,
        }
    }
}

/// Tabs in insertion order. Each remembers its selected leaf; only the active tab has focus.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    tabs: BTreeMap<TabId, Tab>,
    active: Option<TabId>,
    sequence: u64,
    close_sequence: u64,
    question: Option<close::Question>,
    start_sequence: u64,
    start_question: Option<grove::StartQuestion>,
    groves: Vec<MenuGrove>,
    notify_after: Option<std::time::Duration>,
    prefs: Prefs,
    /// The folder a door asked for in a grove, until Groves has answered for that grove.
    asked: Option<(GroveName, PathBuf)>,
    /// Something to tell the person that no command of the same step carries.
    said: Option<Text>,
}

impl State {
    /// Apply every model-relevant setting from `apps/terminal.toml` live.
    pub fn apply_settings(&mut self, settings: &settings::Settings) {
        self.prefs.when_stopped = settings.when_stopped;
        self.prefs.without_grove = settings.without_grove;
        self.prefs.colour_by_grove = settings.colour_by_grove;
        self.prefs.marks = settings.marks;
        self.notify_after = Some(std::time::Duration::from_secs(u64::from(
            settings.notify_after,
        )));
    }
    /// What a tab does when its grove is stopped (`tabs.when-stopped`).
    pub fn set_when_stopped(&mut self, when_stopped: settings::WhenStopped) {
        self.prefs.when_stopped = when_stopped;
    }
    /// Current `tabs.when-stopped` preference.
    pub const fn when_stopped(&self) -> settings::WhenStopped {
        self.prefs.when_stopped
    }
    /// What an untargeted tab does when no grove exists (`tabs.without-grove`).
    pub fn set_without_grove(&mut self, without_grove: settings::WithoutGrove) {
        self.prefs.without_grove = without_grove;
    }
    /// Current `tabs.without-grove` preference.
    pub const fn without_grove(&self) -> settings::WithoutGrove {
        self.prefs.without_grove
    }
    /// Whether the tab underline and split markers use the grove's dye (`tabs.colour-by-grove`).
    pub fn set_colour_by_grove(&mut self, colour_by_grove: bool) {
        self.prefs.colour_by_grove = colour_by_grove;
    }
    /// Current `tabs.colour-by-grove` preference.
    pub const fn colour_by_grove(&self) -> bool {
        self.prefs.colour_by_grove
    }
    /// Whether command marks are shown in the gutter (`commands.marks`).
    pub fn set_marks(&mut self, marks: bool) {
        self.prefs.marks = marks;
    }
    /// Current `commands.marks` preference.
    pub const fn marks(&self) -> bool {
        self.prefs.marks
    }
    /// How long a command must have run before a hidden tab's finish is worth a notification
    /// (`commands.notify-after`). Takes effect for the next command that ends.
    pub fn set_notify_after(&mut self, after: std::time::Duration) {
        self.notify_after = Some(after);
    }
    /// The sentence the last step left to be shown, once.
    pub fn take_notice(&mut self) -> Option<Text> {
        self.said.take()
    }
    /// New-tab targets in menu order, then the host, even with no groves.
    pub fn targets(&self) -> impl Iterator<Item = &Target> {
        self.groves
            .iter()
            .map(|row| &row.target)
            .chain(std::iter::once(&Target::Host))
    }
    /// The focused leaf across the entire window.
    pub fn focused(&self) -> Option<PaneId> {
        self.tabs.get(&self.active?).map(|t| t.selected)
    }
    /// The layout and sessions of one tab, independent of its visibility.
    pub fn tree(&self, id: TabId) -> Option<&Tree> {
        self.tabs.get(&id).map(|t| &t.root)
    }
    /// How the command given on the command line ended, once it has.
    pub fn exit(&self, id: PaneId) -> Option<Exit> {
        self.tabs.values().find_map(|t| t.root.get(id))?.run?.exit
    }
    fn owner(&self, id: PaneId) -> Option<TabId> {
        self.tabs
            .iter()
            .find(|(_, t)| t.root.get(id).is_some())
            .map(|(id, _)| *id)
    }
    fn fresh(&mut self) -> Option<PaneId> {
        self.sequence = self.sequence.checked_add(1)?;
        Some(PaneId(self.sequence))
    }
    fn activate(&mut self, id: TabId) {
        if let Some(t) = self.tabs.get_mut(&id) {
            self.active = Some(id);
            t.unseen_finish = false;
            t.unseen_output = false;
        }
    }
    fn after_close(&mut self, id: TabId) -> Command {
        if self.active == Some(id) {
            self.active = None;
            if let Some(next) = self
                .tabs
                .range(id..)
                .next()
                .or_else(|| self.tabs.last_key_value())
                .map(|(id, _)| *id)
            {
                self.activate(next);
            }
        }
        if self.tabs.is_empty() {
            Command::CloseWindow
        } else {
            Command::None
        }
    }
    fn remove_pane(&mut self, id: PaneId) -> Command {
        if let Some(owner) = self.owner(id)
            && let Some(tab) = self.tabs.remove(&owner)
        {
            let Some((root, neighbour)) = tab.root.without(id) else {
                return self.after_close(owner);
            };
            let selected = if tab.selected == id {
                neighbour
            } else {
                tab.selected
            };
            self.tabs.insert(
                owner,
                Tab {
                    root,
                    selected,
                    unseen_output: tab.unseen_output,
                    unseen_finish: tab.unseen_finish,
                },
            );
        }
        Command::None
    }
    fn exited(&mut self, id: PaneId, exit: Exit) -> Command {
        let Some(owner) = self.owner(id) else {
            return Command::None;
        };
        let active = self.active == Some(owner);
        let Some(tab) = self.tabs.get_mut(&owner) else {
            return Command::None;
        };
        let Some(session) = tab.root.get_mut(id) else {
            return Command::None;
        };
        let Some(run) = session.run.as_mut() else {
            return self.remove_pane(id);
        };
        run.exit.get_or_insert(exit);
        session.running = false;
        if !active {
            tab.unseen_finish = true;
        }
        Command::None
    }
    fn event(&mut self, event: Event) -> Command {
        self.advance(event, &BTreeMap::new())
    }
    fn advance(&mut self, event: Event, jobs: &BTreeMap<PaneId, Foreground>) -> Command {
        let before = self.focused();
        let command = self.reduce(event, jobs);
        self.invalidate_close(before);
        self.invalidate_start(before);
        command
    }
    fn reduce(&mut self, event: Event, jobs: &BTreeMap<PaneId, Foreground>) -> Command {
        match event {
            Event::Started => (),
            Event::TargetsChanged(targets) => self.groves = menu::ordered(targets),
            Event::ChooseHost => return self.explicit_tab(Target::Host),
            Event::OpenHost(folder) => return self.open_host(folder),
            Event::OpenGrove(name, folder) => {
                self.asked = folder.map(|folder| (name.clone(), folder));
                return Command::ReadGrove(name, Placement::Tab);
            }
            Event::ChooseGrove(name) => {
                self.asked = None;
                return Command::ReadGrove(name, Placement::Tab);
            }
            Event::GroveRead(name, place, rows) => return self.choose(name, place, rows),
            Event::SplitCurrent(axis) => {
                self.asked = None;
                return self.split_choice(axis, None);
            }
            Event::SplitGrove(name, axis) => {
                self.asked = None;
                return self.split_choice(axis, Some(name));
            }
            Event::CloseFocused => {
                return self.request_close(self.focused().map_or(Scope::Window, Scope::Pane), jobs);
            }
            Event::MoveFocus(direction) => {
                if let Some(tab) = self.active.and_then(|id| self.tabs.get_mut(&id))
                    && let Some(id) = tab.root.neighbour(tab.selected, direction)
                {
                    tab.selected = id;
                }
            }
            Event::Resize(id, share) => {
                self.tabs.values_mut().any(|tab| tab.root.resize(id, share));
            }
            Event::ShowMenu => return Command::ShowMenu,
            Event::OpenGroves => return Command::OpenGroves,
            Event::NewDefaultTab => return Command::ReadDefault,
            Event::DefaultRead(answer) => return self.open_default(answer),
            Event::GroveStatus(id, status) => return self.grove_status(id, status, false),
            Event::GroveDeadline(id, status) => return self.grove_status(id, status, true),
            Event::SpawnFailed(id) => return self.spawn_failed(id),
            Event::NewTab(target) => {
                let Some(id) = self.fresh() else {
                    return Command::IdExhausted;
                };
                let session = Session::new(id, target.clone());
                self.tabs.insert(
                    TabId(id),
                    Tab {
                        root: Tree::Pane(session),
                        selected: id,
                        unseen_output: false,
                        unseen_finish: false,
                    },
                );
                self.activate(TabId(id));
                return Command::Start(id, target);
            }
            Event::Split { pane, axis, target } => {
                let Some(owner) = self.owner(pane) else {
                    return Command::None;
                };
                let Some(id) = self.fresh() else {
                    return Command::IdExhausted;
                };
                if let Some(tab) = self.tabs.get_mut(&owner) {
                    let mut session = Session::new(id, target.clone());
                    session.selection = menu::Selection::Explicit(None);
                    tab.root.split(pane, axis, session);
                    tab.selected = id;
                    self.activate(owner);
                    return Command::Start(id, target);
                }
            }
            Event::PreviousTab | Event::NextTab => {
                use std::ops::Bound::{Excluded, Unbounded};
                if let Some(id) = self.active {
                    let neighbour = if event == Event::NextTab {
                        self.tabs
                            .range((Excluded(id), Unbounded))
                            .next()
                            .or_else(|| self.tabs.first_key_value())
                    } else {
                        self.tabs
                            .range(..id)
                            .next_back()
                            .or_else(|| self.tabs.last_key_value())
                    };
                    if let Some((&other, _)) = neighbour {
                        self.activate(other);
                    }
                }
            }
            Event::CloseCurrent => {
                return self.request_close(self.active.map_or(Scope::Window, Scope::Tab), jobs);
            }
            Event::CloseTab(id) => return self.request_close(Scope::Tab(id), jobs),
            Event::ClosePane(id) => return self.request_close(Scope::Pane(id), jobs),
            Event::CloseWindow => return self.request_close(Scope::Window, jobs),
            Event::CloseAnswered(id, action) => return self.answer_close(id, action, jobs),
            Event::StartAnswered(id, action) => return self.answer_start(id, action),
            Event::SessionExited(id) => return self.remove_pane(id),
            Event::RunCommand(command) => {
                let Some(id) = self.fresh() else {
                    return Command::IdExhausted;
                };
                let mut session = Session::new(id, Target::Host);
                session.title = Text::new(command.name());
                session.run = Some(Run::default());
                self.tabs.insert(
                    TabId(id),
                    Tab {
                        root: Tree::Pane(session),
                        selected: id,
                        unseen_output: false,
                        unseen_finish: false,
                    },
                );
                self.activate(TabId(id));
                return Command::Run(id, command);
            }
            Event::Exited(id, exit) => return self.exited(id, exit),
            Event::FocusTab(id) => self.activate(id),
            Event::FocusPane(id) => {
                if let Some(owner) = self.owner(id)
                    && let Some(tab) = self.tabs.get_mut(&owner)
                {
                    tab.selected = id;
                    self.activate(owner);
                }
            }
            Event::Title(id, title) => {
                if let Some(session) = self.session_mut(id) {
                    session.title = title;
                }
            }
            Event::Directory(id, dir) => {
                if let Some(session) = self.session_mut(id) {
                    session.directory = Some(dir);
                }
            }
            Event::Output(id) => {
                if let Some(owner) = self.owner(id)
                    && self.active != Some(owner)
                    && let Some(tab) = self.tabs.get_mut(&owner)
                {
                    tab.unseen_output = true;
                }
            }
            Event::DirectoryCleared(id) => {
                if let Some(session) = self.session_mut(id) {
                    session.directory = None;
                }
            }
            Event::Mark(id, mark) => {
                if let Some(block) =
                    self.mark(id, mark, self.notify_after.unwrap_or(blocks::NOTIFY_AFTER))
                {
                    return Command::Completed(id, block);
                }
            }
            Event::CommandStarted(id) | Event::CommandFinished(id) => {
                if let Some(owner) = self.owner(id)
                    && let Some(tab) = self.tabs.get_mut(&owner)
                    && let Some(session) = tab.root.get_mut(id)
                {
                    session.running = matches!(event, Event::CommandStarted(_));
                    if !session.running && self.active != Some(owner) {
                        tab.unseen_finish = true;
                    }
                }
            }
        }
        Command::None
    }
    fn session_mut(&mut self, id: PaneId) -> Option<&mut Session> {
        self.tabs.values_mut().find_map(|t| t.root.get_mut(id))
    }
}
impl Session {
    fn new(id: PaneId, target: Target) -> Self {
        Self {
            id,
            target,
            title: Text::new(""),
            directory: None,
            waiting: None,
            selection: menu::Selection::Automatic,
            running: false,
            phase: blocks::Phase::default(),
            run: None,
        }
    }

    /// The title the shell reported, without the grove's name when it leads: the chip beside the
    /// title already says it.
    fn reported_title(&self) -> &str {
        let title = self.title.as_str();
        let Target::Grove { name, .. } = &self.target else {
            return title;
        };
        title
            .strip_prefix(name.as_str())
            .and_then(|rest| rest.strip_prefix(':'))
            .map_or(title, str::trim_start)
    }

    /// The title, followed by how a command's child ended once it has.
    fn shown_title(&self) -> Text {
        let title = self.reported_title();
        match self.run.and_then(|run| run.exit) {
            Some(exit) if title.is_empty() => Text::new(exit.label()),
            Some(exit) => Text::new(format!("{title} ({})", exit.label())),
            None => Text::new(title),
        }
    }
}

/// User actions and reports from a session (stale IDs are harmless).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Window activation; does not implicitly start a shell.
    Started,
    /// Replace the menu snapshot, leaving existing sessions alone.
    TargetsChanged(Vec<GroveInfo>),
    /// Explicit request for the host.
    ChooseHost,
    /// Another app asked for a tab on the host, in this folder, which the caller has seen
    /// exist; `None` is the shell's own start (the door, #1350).
    OpenHost(Option<PathBuf>),
    /// Another app asked for a tab in this grove. It takes the menu's route; a folder inside
    /// a grove cannot be chosen yet (#1008), so one that is not the grove's own is said so.
    OpenGrove(GroveName, Option<PathBuf>),
    /// The menu or a shortcut selected this grove by name.
    ChooseGrove(GroveName),
    /// Current port rows for a named choice; an unavailable service yields no rows.
    GroveRead(GroveName, Placement, Vec<GroveInfo>),
    /// Open the chooser from the keyboard.
    ShowMenu,
    /// Hand off creation to Groves.
    OpenGroves,
    /// Open a window's first tab or another tab without specifying a place.
    NewDefaultTab,
    /// Answer to one new tab request, never cached as a preference.
    DefaultRead(Result<Option<GroveInfo>, PortError>),
    /// Start progress for this pending pane. None means failure or removal.
    GroveStatus(PaneId, Option<GroveState>),
    /// Last check before giving up, in case a change notification was lost.
    GroveDeadline(PaneId, Option<GroveState>),
    /// No child was started. A child that ran and exited is SessionExited instead.
    SpawnFailed(PaneId),
    /// Append and activate a tab.
    NewTab(Target),
    /// Cycle in display order, wrapping at either end.
    NextTab,
    /// Cycle in reverse display order.
    PreviousTab,
    /// Ask to close the whole window, including hidden tabs.
    CloseWindow,
    /// The action returned by one particular close dialog.
    CloseAnswered(CloseId, alder_view::ActionId),
    /// The action returned by one particular start-stopped-grove dialog (`tabs.when-stopped = "ask"`).
    StartAnswered(StartId, alder_view::ActionId),
    /// Remove the tab that owns focus.
    CloseCurrent,
    /// Remove a tab and every session it owns.
    CloseTab(TabId),
    /// Close only the selected pane, or its tab if it is the last.
    CloseFocused,
    /// Move to an adjacent pane in the current tab.
    MoveFocus(Direction),
    /// Dragged the separator between two subtrees.
    Resize(DividerId, Share),
    /// Split in the focused target, revalidating any grove.
    SplitCurrent(Axis),
    /// Split in a grove chosen from the menu.
    SplitGrove(GroveName, Axis),
    /// Close a single session.
    ClosePane(PaneId),
    /// Split a leaf and focus the new session.
    Split {
        /// Existing leaf to divide.
        pane: PaneId,
        /// Direction of subdivision.
        axis: Axis,
        /// Target for the new session.
        target: Target,
    },
    /// Recall the tab's selected pane.
    FocusTab(TabId),
    /// Activate the pane and its containing tab.
    FocusPane(PaneId),
    /// A session reported a title.
    Title(PaneId, Text),
    /// A session reported its working directory.
    Directory(PaneId, PathBuf),
    /// The session no longer reports a local directory.
    DirectoryCleared(PaneId),
    /// The grid received output.
    Output(PaneId),
    /// The session ended: remove its pane.
    SessionExited(PaneId),
    /// Open a tab on the host that runs the caller's own command (#758). Never offered by
    /// the palette or the menu, and never built from a place, a folder or a door.
    RunCommand(HostCommand),
    /// The child ended. A shell's pane goes; a command's pane stays, saying how it ended.
    Exited(PaneId, Exit),
    /// An observed shell-property batch from one session.
    Mark(PaneId, blocks::Mark),
    /// Shell integration reported activity.
    CommandStarted(PaneId),
    /// Shell integration reported completion.
    CommandFinished(PaneId),
}
/// Effects in addition to reconciling the window and dropping the sessions no longer present.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// No further work.
    None,
    /// Revalidate the selected name, not its former position.
    ReadGrove(GroveName, Placement),
    /// Present the same chooser as the arrow button.
    ShowMenu,
    /// Ask the launcher to open Groves.
    OpenGroves,
    /// An explicit choice failed; do not substitute another session.
    Notice(Text),
    /// Ask Groves for the current default.
    ReadDefault,
    /// Subscribe to the named grove and recheck it, closing the lookup/watch race.
    WatchGrove(PaneId, GroveName),
    /// Ask Groves to start the watched grove once.
    StartGrove(PaneId),
    /// Start a backend session reporting events with this pane's id.
    Start(PaneId, Target),
    /// Start a host shell in this folder, in this pane.
    StartAt(PaneId, PathBuf),
    /// Start the caller's command on the host in this pane, as its argument vector.
    Run(PaneId, HostCommand),
    /// Associate completion with backend rows and deliver any one-shot notification.
    Completed(PaneId, blocks::Block),
    /// The window was closed explicitly or its last tab was removed.
    CloseWindow,
    /// There is no unused pane identity left.
    IdExhausted,
}

/// Advance one event; no backend, toolkit, clock or filesystem is consulted.
pub fn step(state: State, event: Event) -> (State, Command) {
    step_with_foregrounds(state, event, &BTreeMap::new())
}

/// Supply fresh evidence on both a close and its answer. Missing observations
/// (including every live pane in `step`) are unknown, never idle.
pub fn step_with_foregrounds(
    mut state: State,
    event: Event,
    jobs: &BTreeMap<PaneId, Foreground>,
) -> (State, Command) {
    let command = state.advance(event, jobs);
    (state, command)
}

#[cfg(test)]
mod tests;
