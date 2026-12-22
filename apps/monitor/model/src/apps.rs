//! The complete process partition behind 14c, independent of the Overview cut.
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};

use alder_apps::door::MonitorDoor;
use alder_domain::Percent;
use alder_proc::machine::Uid;
use alder_proc::{AppKey, GroupKey, GroveKey, Pid, ProcRecord, ProcessRef};
use alder_view::{
    Action, ActionId, Chip, Column, EmptyState, Figure, IconName, Label, Lead, Level, RowId, Sort,
    Table, TableRow, Text, Tone, UsageRow, ViewError,
};

use crate::{
    Activity, Readings,
    ending::{RowKey, Target},
    groups::{Accounts, Totals},
    overview::rate,
    size,
};

#[cfg(test)]
mod tests;

/// Ask Groves, never the signal port. Refuse a vanished or no longer running row.
/// # Errors
/// Propagates lookup and lifecycle failures without a fallback.
pub fn stop(
    port: &dyn groves_core::port::Groves,
    key: &GroveKey,
) -> Result<(), groves_core::port::PortError> {
    use groves_core::{
        kernel::GroveName,
        port::{GroveState, PortError},
    };
    let name = GroveName::parse(key.as_str())
        .map_err(|error| PortError::Malformed(format!("Invalid grove name: {error:?}")))?;
    let rows = port.list()?;
    let mut matching = rows.iter().filter(|r| r.name == name);
    if matching
        .next()
        .is_none_or(|row| row.state != GroveState::Running)
        || matching.next().is_some()
    {
        return Err(PortError::Refused("Grove is no longer running".into()));
    }
    port.stop(&name)
}

/// Inputs to the Apps & groves selection, including an unavailable partition.
pub enum Event<'a> {
    /// Show this group, even if the window has not yet received a sample.
    Open(MonitorDoor),
    /// A refresh, or the current partition immediately after a request.
    Sample(Option<&'a Apps>),
}

/// User choices survive a refresh and follow identities, never row positions.
#[derive(Clone, Debug, Default)]
pub struct Choices {
    /// Groups opened by the person, independently of temporary search matches.
    pub expanded: BTreeSet<GroupKey>,
    /// Case-insensitive substring of an app, grove or process name.
    query: String,
    sort: SortBy,
    pending: Option<GroupKey>,
    selected: Option<GroupKey>,
}

#[derive(Clone, Copy, Debug)]
struct SortBy {
    column: Option<usize>,
    descending: bool,
}

impl Default for SortBy {
    fn default() -> Self {
        Self {
            column: Some(0),
            descending: true,
        }
    }
}

impl Choices {
    /// Return the row to focus once, not on ordinary refreshes. An unavailable
    /// partition cannot answer a request; an available one answers even a miss.
    pub fn step(&mut self, event: Event<'_>) -> Option<GroupKey> {
        match event {
            Event::Open(door) => {
                self.search(String::new());
                self.selected = None;
                self.pending = Some(match door {
                    MonitorDoor::Grove(name) => GroupKey::Grove(GroveKey::new(name.as_str())),
                    MonitorDoor::App(id) => GroupKey::App(AppKey::new(id.as_str())),
                });
                None
            }
            Event::Sample(None) => None,
            Event::Sample(Some(apps)) => {
                let present = |key: &GroupKey| apps.groups.iter().any(|g| &g.key == key);
                if self.selected.as_ref().is_some_and(|key| !present(key)) {
                    self.selected = None;
                }
                let key = self.pending.take().filter(present)?;
                if matches!(key, GroupKey::Grove(_)) {
                    self.expanded.insert(key.clone());
                }
                self.selected = Some(key.clone());
                Some(key)
            }
        }
    }

    /// A cold request still needs the Apps & groves page.
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Text to show in the search field.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// `None` is Name. A new numeric column starts with the largest value.
    pub fn sort(&mut self, column: Option<usize>) {
        let descending = if self.sort.column == column {
            !self.sort.descending
        } else {
            column.is_some()
        };
        self.sort = SortBy { column, descending };
    }

    /// Search replaces the tree with its results and never changes the tree.
    pub fn search(&mut self, query: String) {
        self.query = query;
    }

    /// Leave the search for this group's place in the tree, opened and selected.
    pub fn show(&mut self, key: GroupKey) {
        self.query.clear();
        self.expanded.insert(key.clone());
        self.selected = Some(key);
    }

    /// Toggle one group without closing its neighbours.
    pub fn toggle(&mut self, key: GroupKey) {
        if !self.expanded.remove(&key) {
            self.expanded.insert(key);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    title: String,
    /// Processes this child row stands for; one for a group.
    count: usize,
    detail: Option<String>,
    lead: Lead,
    chip: Option<Chip>,
    totals: Totals,
    cpu_limit: Option<u64>,
    memory_limit: Option<alder_proc::Bytes>,
    /// What End on this row would act on; empty where it offers none.
    processes: Vec<ProcessRef>,
    /// A child's whole command, its identity across samples.
    command: Option<String>,
    /// The folders its processes are in, as they would be shown. Only search reads them.
    folders: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Group {
    key: GroupKey,
    parent: Line,
    children: Vec<Line>,
    grove: Option<Footer>,
}

/// Actions beneath one expanded grove.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Footer {
    /// Target from the directory, not a display label.
    pub key: GroveKey,
    /// Number accounted to this cgroup, if it was readable.
    pub processes: Option<u32>,
    /// Updating groves, and live ones (#438), cannot be stopped here.
    pub can_stop: bool,
}

/// One sample with raw sort keys and distinct missing counters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Apps {
    groups: Vec<Group>,
    owners: BTreeMap<ProcessRef, Uid>,
    /// Monitor's own user.
    pub viewer: Option<Uid>,
    /// Every process of the sample.
    pub alive: BTreeSet<ProcessRef>,
    capacity: u64,
    /// Counts across the whole sample, unaffected by filtering.
    pub summary: String,
}

/// Kit table with identities and the extra in-place grove footers of 14c.
pub struct View {
    /// Sortable columns and expanded rows.
    pub table: Table,
    /// Group identities for the top-level rows.
    pub keys: BTreeMap<RowId, GroupKey>,
    /// Only expanded groves have actions.
    pub footers: BTreeMap<RowId, Footer>,
    /// Every row's identity, and the processes End on it would act on in this
    /// sample: none where no button belongs.
    pub ends: BTreeMap<RowId, Target>,
    /// Name is the leading column rather than a numeric figure.
    pub name_descending: Option<bool>,
    /// Takes the tree's place while something is searched for.
    pub search: Option<Search>,
}

/// The results of 14l and 14r. Names and processes' folders: no argument or file is searched.
pub struct Search {
    /// Apps and groves whose names match.
    pub groups: Vec<Hit>,
    /// Processes whose names or folders match, wherever they run.
    pub processes: Vec<Hit>,
    /// "1 grove, 3 processes match “rust”".
    pub footer: String,
    /// What 14r says where nothing matches.
    pub empty: Option<EmptyState>,
}

/// One result, with processor and memory figures.
pub struct Hit {
    /// Its row; [`View::ends`] says what End on it acts on.
    pub row: UsageRow,
    /// The bytes of the title that matched.
    pub mark: (usize, usize),
    /// Where the row lives in the tree.
    pub key: GroupKey,
}

/// Where `query` appears in `name`, letter for letter, ignoring case.
fn literal(query: &str, name: &str) -> Option<(usize, usize)> {
    let [(from, to)] = alder_command::marks(query, name)[..] else {
        return None;
    };
    (name.get(from..to)?.to_lowercase() == query.to_lowercase()).then_some((from, to))
}

/// A folder as search reads and shows it: a home folder becomes `~`. The root and the home folder
/// itself are where everything is, so they are no one's folder.
fn folder(path: &std::path::Path) -> Option<String> {
    let path = path.to_str()?;
    let under_home = path
        .strip_prefix("/var/home/")
        .or_else(|| path.strip_prefix("/home/"));
    let shown = match under_home {
        Some(rest) => format!("~/{}", rest.split_once('/')?.1),
        None => (path != "/").then(|| path.to_owned())?,
    };
    Some(shown.chars().filter(|c| !c.is_control()).collect())
}

fn holds(folder: &str, query: &str) -> bool {
    folder.to_lowercase().contains(&query.to_lowercase())
}

fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn processes(n: usize) -> String {
    format!("{n} {}", if n == 1 { "process" } else { "processes" })
}

fn child(p: &ProcRecord, r: &Readings, build: Option<&Activity>) -> Line {
    let before = r.previous_processes.as_ref().and_then(|prev| {
        Some((
            prev.lookup(p.process)?.usage,
            r.processes.at().saturating_sub(prev.at()),
        ))
    });
    // Group by the complete command, but do not copy arbitrary command-line
    // arguments (possibly credentials) into a label or a search result.
    let title = match build {
        Some(Activity::Build {
            process, command, ..
        }) if *process == p.process => command.as_str(),
        _ => p
            .command
            .as_str()
            .split_whitespace()
            .next()
            .and_then(|s| s.rsplit('/').next())
            .filter(|s| !s.is_empty())
            .unwrap_or("Process"),
    };
    Line {
        title: title.chars().filter(|c| !c.is_control()).collect(),
        count: 1,
        detail: r
            .tasks
            .get(&p.process)
            .map(|(_, note)| note.as_str().to_owned()),
        lead: r
            .tasks
            .get(&p.process)
            .map_or(Lead::None, |(icon, _)| Lead::Icon(icon.clone())),
        chip: None,
        totals: Totals::between(before, p.usage),
        cpu_limit: None,
        memory_limit: None,
        // Pid 1 is the session's own floor.
        processes: (p.process.pid != Pid::new(1))
            .then_some(p.process)
            .into_iter()
            .collect(),
        command: Some(p.command.as_str().to_owned()),
        folders: r
            .folders
            .get(&p.process)
            .and_then(|f| folder(f))
            .into_iter()
            .collect(),
    }
}

/// The process a grove's container was started with: ending it ends the grove,
/// which only Groves does.
fn container_init(members: &[ProcRecord]) -> Option<ProcessRef> {
    let inside: BTreeSet<Pid> = members.iter().map(|p| p.process.pid).collect();
    members
        .iter()
        .filter(|p| p.parent.is_none_or(|parent| !inside.contains(&parent)))
        .min_by_key(|p| (p.process.start, p.process.pid))
        .map(|p| p.process)
}

fn children(members: &[ProcRecord], r: &Readings, build: Option<&Activity>) -> Vec<Line> {
    let mut commands = BTreeMap::new();
    for p in members {
        let line = child(p, r, build);
        commands
            .entry(p.command.as_str())
            .and_modify(|(old, n): &mut (Line, usize)| {
                // Bounded by the length of the source slice.
                *n = n.saturating_add(1);
                old.totals = old.totals.plus(line.totals);
                old.processes.extend(line.processes.iter().copied());
                old.folders.extend(line.folders.iter().cloned());
            })
            .or_insert((line, 1));
    }
    commands
        .into_values()
        .map(|(mut line, n)| {
            line.count = n;
            line
        })
        .collect()
}

impl Apps {
    pub(crate) fn new(r: &Readings, accounts: &Accounts) -> Option<Self> {
        let mut groups = Vec::new();
        for group in &accounts.groups.as_ref().ok()?.groups {
            let mut parent = Line {
                title: String::new(),
                count: 1,
                detail: Some(processes(group.members.len())),
                lead: Lead::None,
                chip: None,
                totals: accounts.totals.get(&group.key).copied().unwrap_or_default(),
                cpu_limit: None,
                memory_limit: None,
                processes: Vec::new(),
                command: None,
                folders: BTreeSet::new(),
            };
            let mut footer = None;
            let mut activity = None;
            match &group.key {
                GroupKey::App(key) => {
                    let app = r.apps.get(key)?;
                    parent.title = app.name.as_str().to_owned();
                    parent.processes = group.members.iter().map(|p| p.process).collect();
                    parent.lead = app.icon.clone().map_or(Lead::None, Lead::App);
                    let mut parts = Vec::new();
                    for (count, noun) in [(app.tabs, "tab"), (app.windows, "window")] {
                        if let Some(n) = count {
                            parts.push(format!("{n} {noun}{}", if n == 1 { "" } else { "s" }));
                        }
                    }
                    if parts.is_empty() || group.members.len() > 1 {
                        parts.push(processes(group.members.len()));
                    }
                    parent.detail = Some(parts.join(" · "));
                }
                GroupKey::Grove(key) => {
                    let grove = r.groves.running.get(key)?;
                    activity = Some(&grove.activity);
                    parent.title = key.as_str().to_owned();
                    parent.lead = Lead::Grove(grove.monogram, grove.dye);
                    let updating = r.groves.updating.contains(key);
                    parent.chip = Some(Chip::Pill {
                        tone: if updating { Tone::Info } else { Tone::Ok },
                        text: Text::new(if updating {
                            "Grove · Updating"
                        } else {
                            "Grove · Running"
                        }),
                    });
                    parent.cpu_limit = grove.processor_limit.map(crate::MilliCores::load);
                    parent.memory_limit = grove.memory_limit;
                    let mut limits = Vec::new();
                    if let Some(cpu) = parent.cpu_limit {
                        limits.push(format!("{} cores", cores(cpu)));
                    }
                    if let Some(memory) = parent.memory_limit {
                        limits.push(size(memory).to_string());
                    }
                    parent.detail = Some(if limits.is_empty() {
                        format!("{} · no limits", processes(group.members.len()))
                    } else {
                        format!("Limited in Groves to {}", limits.join(" and "))
                    });
                    footer = Some(Footer {
                        key: key.clone(),
                        processes: r.cgroups.lookup(&grove.cgroup).map(|g| g.processes),
                        can_stop: !updating && r.groves.stoppable(),
                    });
                }
                GroupKey::System => {
                    if group.members.is_empty() {
                        continue;
                    }
                    parent.title = "System".into();
                    parent.lead = Lead::Icon(IconName::new("settings").ok()?);
                }
            }
            let mut children = children(&group.members, r, activity);
            if matches!(group.key, GroupKey::Grove(_))
                && let Some(init) = container_init(&group.members)
            {
                for child in &mut children {
                    child.processes.retain(|p| *p != init);
                }
            }
            if group.key == GroupKey::System {
                parent.totals = children
                    .iter()
                    .map(|c| c.totals)
                    .reduce(Totals::plus)
                    .unwrap_or_default();
            }
            groups.push(Group {
                key: group.key.clone(),
                parent,
                children,
                grove: footer,
            });
        }
        let n = r.apps.len();
        let mut summary = format!("{n} app{}", if n == 1 { "" } else { "s" });
        if r.groves.available() {
            let stopped = r.groves.stopped;
            summary.push_str(&format!(
                "   ·   {} groves running, {stopped} stopped",
                r.groves.running.len()
            ));
        }
        summary.push_str(&format!(
            "   ·   {}",
            processes(r.processes.records().len())
        ));
        Some(Self {
            groups,
            owners: r.details.iter().map(|(&p, d)| (p, d.owner)).collect(),
            viewer: r.viewer,
            alive: r.processes.records().iter().map(|p| p.process).collect(),
            capacity: r.capacity(),
            summary,
        })
    }

    /// Build a checked table. Sort values numerically before formatting; absent values
    /// come last in either direction. A child hit reveals its group during a search.
    /// # Errors
    /// Rejects malformed row identities and inconsistent columns.
    pub fn view(&self, choices: &Choices) -> Result<View, ViewError> {
        let network = self.groups.iter().any(|g| {
            g.parent.totals.network.is_some()
                || g.children.iter().any(|c| c.totals.network.is_some())
        });
        let mut names = vec!["Processor", "Memory", "Disk"];
        if network {
            names.push("Network");
        }
        let columns = names
            .iter()
            .map(|name| {
                Ok(Column {
                    title: Text::new(*name),
                    sortable: true,
                    label: Label::new(format!("Sort by {name}"))?,
                })
            })
            .collect::<Result<Vec<_>, ViewError>>()?;
        let mut order = choices.sort;
        if order.column.is_some_and(|i| i >= columns.len()) {
            order = SortBy::default();
        }
        let sort = order.column.map(|column| Sort {
            column,
            descending: order.descending,
        });
        let query = choices.query.trim();
        let mut groups: Vec<_> = self.groups.iter().enumerate().collect();
        groups.sort_by(|(_, a), (_, b)| order.compare(&a.parent, &b.parent));
        let mut keys = BTreeMap::new();
        let mut selected = None;
        let mut footers = BTreeMap::new();
        let mut ends = BTreeMap::new();
        let target = |key: &crate::apps::GroupKey, line: &Line| Target {
            row: RowKey {
                group: key.clone(),
                command: line.command.clone(),
            },
            title: line.name(),
            // Only what could be signalled: with no known owner there is no button.
            processes: line
                .processes
                .iter()
                .filter(|_| self.viewer.is_some())
                .filter_map(|p| Some((*p, Some(*self.owners.get(p)?))))
                .collect(),
            viewer: self.viewer,
        };
        let mut rows = Vec::new();
        let mut results = (Vec::new(), Vec::new());
        for (i, group) in groups {
            let id = format!("group-{i}");
            if !query.is_empty() {
                if let Some(mark) = literal(query, &group.parent.title) {
                    let mut line = group.parent.clone();
                    if matches!(group.key, GroupKey::Grove(_)) {
                        let mut parts = vec![processes(line.processes.len().max(group.size()))];
                        if let Some((used, limit)) = line.totals.cpu.zip(line.cpu_limit) {
                            parts.push(format!("{} of {} cores", cores(used.get()), cores(limit)));
                        }
                        parts.extend(line.totals.memory.map(|m| size(m).to_string()));
                        line.detail = Some(parts.join(" · "));
                    }
                    let mut row = line.row(id, self.capacity, 2)?;
                    // The detail already says the limits.
                    for figure in &mut row.figures {
                        figure.sub = None;
                    }
                    ends.insert(row.id.clone(), target(&group.key, &group.parent));
                    results.0.push(Hit {
                        row,
                        mark,
                        key: group.key.clone(),
                    });
                }
                for (j, c) in group.children.iter().enumerate() {
                    let name = literal(query, &c.title);
                    // A match by folder alone says which folder, and marks nothing in the name.
                    let folder = match name {
                        Some(_) => None,
                        None => c.folders.iter().find(|f| holds(f, query)),
                    };
                    if name.is_some() || folder.is_some() {
                        let mark = name.unwrap_or((0, 0));
                        results
                            .1
                            .push((format!("child-{i}-{j}"), group, c, mark, folder));
                    }
                }
                continue;
            }
            let expanded = choices.expanded.contains(&group.key);
            let row = group.parent.row(id, self.capacity, columns.len())?;
            if choices.selected.as_ref() == Some(&group.key) {
                selected = Some(row.id.clone());
            }
            keys.insert(row.id.clone(), group.key.clone());
            ends.insert(row.id.clone(), target(&group.key, &group.parent));
            let mut children = Vec::new();
            if expanded {
                if let Some(f) = &group.grove {
                    footers.insert(row.id.clone(), f.clone());
                }
                let mut lines: Vec<_> = group.children.iter().enumerate().collect();
                lines.sort_by(|(_, a), (_, b)| order.compare(a, b));
                for (j, c) in lines {
                    let row = c.row(format!("child-{i}-{j}"), self.capacity, columns.len())?;
                    ends.insert(row.id.clone(), target(&group.key, c));
                    children.push(row);
                }
            }
            rows.push(TableRow {
                row,
                children,
                expanded,
            });
        }
        results.1.sort_by(|a, b| order.compare(a.2, b.2));
        let mut found = Vec::new();
        for (id, group, c, mark, folder) in results.1 {
            let mut line = c.clone();
            let mut parts = Vec::new();
            if line.count > 1 {
                parts.push(format!("×{}", line.count));
            }
            parts.push(if group.key == GroupKey::System {
                "on this computer".to_owned()
            } else {
                format!("in {}", group.parent.title)
            });
            parts.extend(folder.cloned());
            parts.extend(line.detail.take());
            line.detail = Some(parts.join(" · "));
            line.count = 1;
            let mut row = line.row(id, self.capacity, 2)?;
            // A child's monospace title is the name alone; the count is in the detail.
            row.label = Label::new(format!("{}, {}", row.label.as_str(), parts.join(", ")))?;
            ends.insert(row.id.clone(), target(&group.key, c));
            found.push(Hit {
                row,
                mark,
                key: group.key.clone(),
            });
        }
        let search = (!query.is_empty())
            .then(|| Search::new(query, results.0, found))
            .transpose()?;
        let mut table = Table::new(Label::new("Apps and groves")?, columns, rows, sort)?;
        if let Some(id) = selected {
            table = table.with_selected(id)?;
        }
        Ok(View {
            table,
            keys,
            footers,
            ends,
            name_descending: order.column.is_none().then_some(order.descending),
            search,
        })
    }
}

impl Group {
    /// Every process of the group, whether or not End may name it.
    fn size(&self) -> usize {
        self.children.iter().map(|c| c.count).sum()
    }
}

impl Search {
    fn new(query: &str, groups: Vec<Hit>, processes: Vec<Hit>) -> Result<Self, ViewError> {
        let groves = groups
            .iter()
            .filter(|h| matches!(h.key, GroupKey::Grove(_)))
            .count();
        let apps = groups.len().saturating_sub(groves);
        let total = groups.len().saturating_add(processes.len());
        let parts: Vec<_> = [
            (apps, "app", "apps"),
            (groves, "grove", "groves"),
            (processes.len(), "process", "processes"),
        ]
        .into_iter()
        .filter(|&(n, ..)| n > 0)
        .map(|(n, one, many)| counted(n, one, many))
        .collect();
        let footer = if total == 0 {
            "0 matches".to_owned()
        } else {
            let verb = if total == 1 { "matches" } else { "match" };
            format!("{} {verb} “{query}”", parts.join(", "))
        };
        let empty = (total == 0)
            .then(|| -> Result<EmptyState, ViewError> {
                Ok(EmptyState {
                    icon: IconName::new("search")?,
                    title: Text::new(format!("Nothing matches “{query}”")),
                    body: Some(Text::new(
                        "Monitor searches the names of apps, groves and processes, \
                         and the folders processes are in. It does not search files.",
                    )),
                    actions: vec![Action::new(
                        ActionId::new("clear")?,
                        Text::new("Clear the search"),
                        Label::new("Clear the search")?,
                    )],
                })
            })
            .transpose()?;
        Ok(Self {
            groups,
            processes,
            footer,
            empty,
        })
    }
}

impl SortBy {
    fn compare(self, a: &Line, b: &Line) -> Ordering {
        let direction = |ord: Ordering| if self.descending { ord.reverse() } else { ord };
        let Some(column) = self.column else {
            return direction(a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        };
        let value = |t: Totals| match column {
            0 => t.cpu.map(|n| n.get()),
            1 => t.memory.map(|n| n.get()),
            2 => t.disk.map(|n| n.get()),
            _ => t.network.map(|n| n.get()),
        };
        match (value(a.totals), value(b.totals)) {
            (Some(x), Some(y)) => direction(x.cmp(&y)),
            (x, y) => y.cmp(&x),
        }
        .then_with(|| a.title.cmp(&b.title))
    }
}

/// A reading in units of one ten-thousandth of a core: to the nearest tenth of a
/// core, and exactly below a tenth, so a little use never reads as none.
pub fn cores(load: u64) -> String {
    let load = if load < 1_000 {
        load
    } else {
        load.saturating_add(500)
            .div_euclid(1_000)
            .saturating_mul(1_000)
    };
    format!("{}.{:04}", load.div_euclid(10_000), load.rem_euclid(10_000))
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

/// The program's name alone. Arguments are not copied into labels or search
/// results: they may hold credentials, and they split one program into many rows.
pub(crate) fn program(command: &str) -> String {
    command
        .split_whitespace()
        .next()
        .and_then(|s| s.rsplit('/').next())
        .filter(|s| !s.is_empty())
        .unwrap_or("Process")
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

fn figure(value: Option<String>, sub: Option<String>) -> Figure {
    Figure {
        level: if value.is_some() {
            Level::Normal
        } else {
            Level::Low
        },
        text: Text::new(value.as_deref().unwrap_or("—")),
        sub: sub.map(Text::new),
        meter: None,
    }
}

impl Line {
    /// The tree's name for it: a child standing for several says how many.
    fn name(&self) -> String {
        if self.count > 1 {
            format!("{} ×{}", self.title, self.count)
        } else {
            self.title.clone()
        }
    }

    /// The row with the first `columns` figures.
    fn row(&self, id: String, capacity: u64, columns: usize) -> Result<UsageRow, ViewError> {
        let t = self.totals;
        let cpu = t
            .cpu
            .zip(self.cpu_limit)
            .map(|(used, limit)| format!("{} of {} cores", cores(used.get()), cores(limit)));
        let memory = self.memory_limit.map(|limit| format!("of {}", size(limit)));
        let mut figures = vec![
            figure(
                t.cpu.map(|v| Percent::of(v.get(), capacity).to_string()),
                cpu,
            ),
            figure(t.memory.map(|v| size(v).to_string()), memory),
            figure(t.disk.map(|v| rate(v).to_string()), None),
        ];
        figures.push(figure(t.network.map(|v| rate(v).to_string()), None));
        figures.truncate(columns);
        let mut label = self.name();
        for (name, f) in ["processor", "memory", "disk", "network"]
            .iter()
            .zip(&figures)
        {
            label.push_str(&format!(", {name} {}", f.text.as_str()));
            if let Some(sub) = &f.sub {
                label.push_str(&format!(" {}", sub.as_str()));
            }
        }
        Ok(UsageRow {
            id: RowId::new(id)?,
            title: Text::new(self.name()),
            detail: self.detail.as_ref().map(Text::new),
            lead: self.lead.clone(),
            chip: self.chip.clone(),
            label: Label::new(label)?,
            figures,
        })
    }
}
