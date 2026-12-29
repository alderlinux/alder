//! One palette, four providers. The search port already has a fake (`MemSearch`);
//! a run covers one root, and a new run on the same adapter cancels the last one.
use crate::{Caret, DocumentId, File, GroveFolder, Origin, Outline, State};
use alder_command::{Candidate, CommandError, Keymap, Provider, search};
use alder_fileops::{
    EntryKind, LookIn, Path, Query, Recents, RecentsError, SearchEvent, SearchRun, Stop, Tree,
};
use alder_view::{
    ActionId, Chip, Hint, IconName, Keycap, Label, Lead, Marks, Palette, PaletteEntry,
    PaletteGroup, Text, ViewError,
};
use groves_core::{
    location::Roots,
    port::{GroveInfo, GroveState, Groves},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroU32,
};

const LIMIT: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryKind<'a> {
    Files(&'a str),
    Symbols(&'a str),
    Line(&'a str),
    Commands(&'a str),
}

pub fn parse(text: &str) -> QueryKind<'_> {
    if let Some(s) = text.strip_prefix('@') {
        QueryKind::Symbols(s)
    } else if let Some(s) = text.strip_prefix(':') {
        QueryKind::Line(s.trim())
    } else if let Some(s) = text.strip_prefix('>') {
        QueryKind::Commands(s)
    } else {
        QueryKind::Files(text)
    }
}

/// Read once per invocation, off the UI thread. Recents can include folders and dead links.
pub fn recent_files(recents: &dyn Recents, tree: &dyn Tree) -> Result<Vec<Path>, RecentsError> {
    Ok(recents
        .list(LIMIT)?
        .into_iter()
        .filter(|r| r.present && tree.stat(&r.path).is_ok_and(|e| e.kind == EntryKind::File))
        .map(|r| r.path)
        .collect())
}

pub struct Files {
    roots: Roots,
    running: Vec<GroveInfo>,
    groves_unavailable: bool,
    pub recent: Option<Result<Vec<Path>, RecentsError>>,
    hits: BTreeSet<Path>,
    runs: Vec<(Path, SearchRun)>,
    incomplete: BTreeSet<Path>,
}

fn path_of(root: &std::path::Path) -> Option<Path> {
    Path::parse(root.to_str()?).ok().filter(|p| !p.is_root())
}

impl Files {
    pub fn new(roots: Roots, groves: &dyn Groves) -> Self {
        let list = groves.list();
        let mut groves_unavailable = list.is_err();
        let running = list
            .unwrap_or_default()
            .into_iter()
            .filter(|g| {
                if g.state != GroveState::Running {
                    return false;
                }
                let valid =
                    g.home == roots.groves.join(g.name.as_str()) && path_of(&g.home).is_some();
                groves_unavailable |= !valid;
                valid
            })
            .collect();
        Self {
            roots,
            running,
            groves_unavailable,
            recent: None,
            hits: BTreeSet::new(),
            runs: Vec::new(),
            incomplete: BTreeSet::new(),
        }
    }

    /// Dropping every previous run also cancels work on a switch to a non-file provider.
    pub fn begin(&mut self, text: &str, mut start: impl FnMut(Query) -> SearchRun) {
        self.runs.clear();
        self.hits.clear();
        self.incomplete.clear();
        let QueryKind::Files(query) = parse(text) else {
            return;
        };
        let roots = std::iter::once(&self.roots.home).chain(self.running.iter().map(|g| &g.home));
        for root in roots.filter_map(|p| path_of(p)) {
            if let Ok(q) = Query::new(query, root.clone(), LookIn::Names, LIMIT, false) {
                self.runs.push((root, start(q)));
            }
        }
    }

    pub fn pending(&self) -> bool {
        !self.runs.is_empty()
    }

    /// Merge overlapping home and grove answers; never treat a partial walk as complete.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        self.runs.retain(|(root, run)| {
            for event in run.drain() {
                match event {
                    SearchEvent::Hit(hit) => {
                        if hit.entry.kind == EntryKind::File && hit.path.is_below(root) {
                            changed |= self.hits.insert(hit.path);
                        }
                    }
                    SearchEvent::End(end) => {
                        if end.stop != Stop::Finished || !end.not_covered.is_empty() {
                            self.incomplete.insert(root.clone());
                        }
                        changed = true;
                        return false;
                    }
                }
            }
            true
        });
        changed
    }

    fn waiting_for_files(&self) -> bool {
        self.pending() || self.recent.is_none()
    }

    fn status(&self) -> String {
        let mut notes = Vec::new();
        if path_of(&self.roots.home).is_none() {
            notes.push("Home not searched".to_owned());
        }
        if self.groves_unavailable {
            notes.push("Running groves unavailable".to_owned());
        }
        if matches!(self.recent, Some(Err(_))) {
            notes.push("Recent files unavailable".to_owned());
        }
        if self.waiting_for_files() {
            notes.push("Searching…".to_owned());
        }
        for root in &self.incomplete {
            notes.push(format!("Not fully searched: {root}"));
        }
        notes.join(" · ")
    }

    // Home also contains ~/Groves. A hit there must not smuggle in a stopped or unknown grove.
    fn classify(&self, path: &Path) -> Option<(File, String)> {
        let parent = path.parent()?.to_string();
        let folder = std::path::Path::new(&parent);
        let (location, detail) = if folder.starts_with(&self.roots.groves) {
            let grove = GroveFolder::locate(path, &self.roots)?;
            (
                Some(grove.chip(&self.running)?),
                grove.breadcrumb().replace(" / ", "/"),
            )
        } else {
            let relative = folder.strip_prefix(&self.roots.home).ok()?;
            (None, format!("~/{}", relative.display()))
        };
        Some((
            File {
                path: path.clone(),
                location,
            },
            detail,
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Tab(DocumentId),
    File(File),
    Jump(Caret),
    Command(ActionId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    Here,
    Beside,
}

#[derive(Debug)]
pub struct Results {
    pub view: Palette,
    status: String,
    refusal: Option<&'static str>,
    targets: BTreeMap<ActionId, Target>,
    moved: bool,
}

impl Results {
    pub fn activate(&self, id: &ActionId, mode: Open) -> Option<Result<Target, &'static str>> {
        let target = self.targets.get(id)?;
        Some(match (mode, target) {
            (Open::Here, _) => Ok(target.clone()),
            (Open::Beside, Target::Tab(_) | Target::File(_)) => Ok(target.clone()),
            (Open::Beside, Target::Jump(_) | Target::Command(_)) => {
                Err("Only files and open documents can be opened beside.")
            }
        })
    }

    pub fn message(&self) -> &str {
        self.refusal.unwrap_or(&self.status)
    }

    /// An attempted activation (including a click) explicitly chooses that row.
    pub fn refuse(&mut self, id: ActionId, message: &'static str) {
        if self.targets.contains_key(&id) {
            self.view.selected = Some(id);
            self.moved = true;
            self.refusal = Some(message);
        }
    }

    /// A late batch may improve the ranking but must not redirect an explicit choice.
    pub fn keep_selection(&mut self, previous: &Self) {
        if previous.moved
            && self.view.query == previous.view.query
            && let Some(id) = &previous.view.selected
            && self.targets.contains_key(id)
        {
            self.view.selected = Some(id.clone());
            self.moved = true;
            self.refusal = previous.refusal;
        }
    }

    pub fn step(&mut self, down: bool) {
        let mut entries = self
            .view
            .groups
            .iter()
            .flat_map(|g| &g.entries)
            .filter(|e| e.enabled);
        if let Some(id) = &self.view.selected {
            self.moved = true;
            if down {
                entries.find(|e| &e.id == id);
            } else {
                entries.rfind(|e| &e.id == id);
            }
        }
        let next = if down {
            entries.next()
        } else {
            entries.next_back()
        };
        if let Some(entry) = next {
            self.view.selected = Some(entry.id.clone());
            self.moved = true;
            self.refusal = None;
        }
    }
}

#[derive(Default)]
struct Rows(Vec<Candidate>);
impl Provider for Rows {
    fn candidates(&self) -> Result<Vec<Candidate>, CommandError> {
        Ok(self.0.clone())
    }
}

#[derive(Default)]
struct Builder {
    groups: Vec<PaletteGroup>,
    targets: BTreeMap<ActionId, Target>,
}

impl Builder {
    fn add(
        &mut self,
        rows: &mut Rows,
        target: Target,
        title: Text,
        detail: Option<String>,
        chip: Option<Chip>,
    ) -> Result<(), ViewError> {
        let (key, lead) = match &target {
            Target::Tab(id) => (
                format!("tab-{}", id.0),
                Lead::Icon(IconName::new("file-text")?),
            ),
            Target::File(file) => {
                // A stable, whitespace-free identity, even for files with equal names.
                let key: String = file
                    .path
                    .to_string()
                    .chars()
                    .flat_map(char::escape_unicode)
                    .collect();
                (key, Lead::Icon(IconName::new("file-text")?))
            }
            Target::Jump(at) => (format!("{}:{}", at.line, at.column), Lead::None),
            Target::Command(id) => (id.as_str().to_owned(), Lead::None),
        };
        let id = ActionId::new(key)?;
        let label = Label::new(format!(
            "{} {}",
            title.as_str(),
            detail.as_deref().unwrap_or_default()
        ))?;
        self.targets.insert(id.clone(), target);
        rows.0.push(Candidate {
            entry: PaletteEntry {
                id,
                lead,
                title,
                marks: Marks::none(),
                subtitle: detail.map(Text::new),
                chip,
                keys: Vec::new(),
                label,
                enabled: true,
            },
            keywords: Vec::new(),
        });
        Ok(())
    }

    fn group(
        &mut self,
        title: &str,
        query: &str,
        provider: &dyn Provider,
    ) -> Result<(), CommandError> {
        let entries: Vec<_> = search(query, &[provider], usize::MAX)?
            .into_iter()
            .map(|hit| hit.entry)
            .collect();
        if !entries.is_empty() {
            self.groups.push(PaletteGroup {
                caption: Some(Text::new(title)),
                entries,
            });
        }
        Ok(())
    }

    fn files(&mut self, state: &State, files: &Files, query: &str) -> Result<(), CommandError> {
        let (mut open, mut grove, mut home, mut recent) = (
            Rows::default(),
            Rows::default(),
            Rows::default(),
            Rows::default(),
        );
        let mut seen = BTreeSet::new();
        for (id, doc) in &state.docs {
            let (detail, chip) = match &doc.origin {
                Origin::File(file, _) => {
                    seen.insert(file.path.clone());
                    (
                        file.path.parent().map(|p| p.to_string()),
                        file.location.clone(),
                    )
                }
                Origin::Untitled(_) => (None, None),
            };
            self.add(
                &mut open,
                Target::Tab(*id),
                crate::view::name(&doc.origin),
                detail,
                chip,
            )?;
        }
        let recents = files
            .recent
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .into_iter()
            .flatten();
        for (path, is_recent) in recents
            .map(|p| (p, true))
            .chain(files.hits.iter().map(|p| (p, false)))
        {
            if !seen.insert(path.clone()) {
                continue;
            }
            let Some((file, detail)) = files.classify(path) else {
                continue;
            };
            let Some(name) = path.name() else { continue };
            let chip = file.location.clone();
            let rows = if chip.is_some() {
                &mut grove
            } else if is_recent {
                &mut recent
            } else {
                &mut home
            };
            self.add(
                rows,
                Target::File(file),
                Text::new(name.as_str()),
                Some(detail),
                chip,
            )?;
        }
        self.group("Open documents", query, &open)?;
        let names = files
            .running
            .iter()
            .map(|g| g.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        self.group(
            &format!("Files in groves · running: {names}"),
            query,
            &grove,
        )?;
        self.group("Files at home", query, &home)?;
        self.group("Recent", query, &recent)
    }

    fn symbols(&mut self, outline: &Outline, query: &str) -> Result<(), CommandError> {
        let mut rows = Rows::default();
        for heading in &outline.headings {
            let at = Caret {
                line: heading.line,
                ..Caret::default()
            };
            self.add(
                &mut rows,
                Target::Jump(at),
                heading.title.clone(),
                Some(format!("Line {}", at.line)),
                None,
            )?;
        }
        for symbol in &outline.symbols {
            let at = symbol.range.start;
            self.add(
                &mut rows,
                Target::Jump(at),
                symbol.name.clone(),
                Some(format!("{} · Line {}", symbol.kind, at.line)),
                None,
            )?;
        }
        self.group("Symbols", query, &rows)
    }
}

fn hint(keys: &[&str], text: &str) -> Result<Hint, ViewError> {
    Ok(Hint {
        keys: keys
            .iter()
            .map(|k| Keycap::new(*k))
            .collect::<Result<_, _>>()?,
        text: Text::new(text),
    })
}

/// `outline` is only the installed snapshot for the current, unmodified revision.
pub fn results(
    query: &str,
    state: &State,
    files: &Files,
    keys: &Keymap,
    outline: Option<&Outline>,
    lines: u32,
) -> Result<Results, CommandError> {
    let mut b = Builder::default();
    let mut status = String::new();
    let kind = parse(query);
    match kind {
        QueryKind::Files(q) => {
            status = files.status();
            b.files(state, files, q)?;
            if !q.trim().is_empty() {
                b.group("Commands", q, keys)?;
            }
        }
        QueryKind::Commands(q) => b.group("Commands", q, keys)?,
        QueryKind::Symbols(q) => {
            if let Some(outline) = outline {
                b.symbols(outline, q)?;
            } else {
                status = "No outline available".into();
            }
        }
        QueryKind::Line(q) => {
            if let Some(line) = q
                .parse::<NonZeroU32>()
                .ok()
                .filter(|n| n.get() <= lines && q.bytes().all(|b| b.is_ascii_digit()))
            {
                let mut rows = Rows::default();
                b.add(
                    &mut rows,
                    Target::Jump(Caret {
                        line,
                        ..Caret::default()
                    }),
                    Text::new(format!("Go to line {line}")),
                    None,
                    None,
                )?;
                b.group("Line", q.trim_start_matches('0'), &rows)?;
            } else if lines == 0 {
                status = "No document open".into();
            } else {
                status = format!("Enter a line from 1 to {lines}");
            }
        }
    }
    if b.groups.is_empty() && status.is_empty() {
        status = "No matches".into();
    }
    // Never let an early Enter run e.g. Close while close.txt could still arrive.
    // The command stays selectable by arrows, click or an explicit `>` query.
    let waiting = matches!(kind, QueryKind::Files(_)) && files.waiting_for_files();
    let mut selected = None;
    let mut targets = BTreeMap::new();
    for entry in b.groups.iter().flat_map(|g| &g.entries) {
        let target = b
            .targets
            .remove(&entry.id)
            .unwrap_or_else(|| Target::Command(entry.id.clone()));
        if selected.is_none() && !(waiting && matches!(target, Target::Command(_))) {
            selected = Some(entry.id.clone());
        }
        targets.insert(entry.id.clone(), target);
    }
    let view = Palette::new(
        Label::new("Quick open")?,
        Label::new("File name, @ symbol, : line, > command")?,
        Text::new(query),
        Text::new("Find a file"),
        b.groups,
        selected,
        vec![
            hint(&["↑", "↓"], "move")?,
            hint(&["↵"], "open")?,
            hint(&["Ctrl", "↵"], "open beside")?,
            hint(&[], "File names in your home and in running groves")?,
        ],
    )?;
    Ok(Results {
        view,
        status,
        refusal: None,
        targets,
        moved: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{WindowView, fixtures, view};
    use alder_command::CommandTable;
    use alder_fileops::{Cancel, FileSpec, MemFs, MemSearch, Search};
    use groves_core::{fake::FakeGroves, kernel::GroveName};
    use proptest::prelude::*;

    fn keys() -> Keymap {
        Keymap::new(CommandTable::new("editor", vec![]).unwrap(), []).unwrap()
    }
    fn fixture() -> (fixtures::Script, fixtures::QuickOpen, Files) {
        let note = fixtures::fixture("quick-open").unwrap();
        let ports = note.script.unwrap();
        let example = note.quick_open.unwrap();
        let mut files = Files::new(ports.roots.clone(), &ports.groves);
        files.recent = Some(recent_files(&example.recents, &example.fs));
        (ports, example, files)
    }

    proptest! {
        #[test]
        fn refusal_follows_the_same_query_and_choice(moves in prop::collection::vec(any::<bool>(), 1..12)) {
            let (ports, example, mut files) = fixture();
            files.begin("cargo", |q| MemSearch::new(&example.fs, ports.roots.clone()).search(q));
            let rows = |query, files: &Files| results(query, &State::default(), files, &keys(), None, 0).unwrap();
            let mut found = rows("cargo", &files);
            let clicked = found.view.groups[1].entries[0].id.clone();
            found.refuse(clicked.clone(), "Cannot open");
            files.poll();
            let mut refreshed = rows("cargo", &files);
            refreshed.keep_selection(&found);
            prop_assert_eq!(refreshed.view.selected.as_ref(), Some(&clicked));
            prop_assert_eq!(refreshed.message(), "Cannot open");
            let mut edited = rows("carg", &files);
            edited.keep_selection(&refreshed);
            prop_assert_ne!(edited.message(), "Cannot open");
            let mut changed = false;
            for down in moves {
                refreshed.step(down);
                changed |= refreshed.view.selected.as_ref() != Some(&clicked);
                prop_assert_eq!(refreshed.message() == "Cannot open", !changed);
            }
        }

        #[test]
        fn only_file_queries_start_searches(text in ".{0,40}",prefix in prop::sample::select(vec!["", "@", ":", ">"])) {
            let (_,_,mut files) = fixture();
            let query = format!("{prefix}{text}");
            let mut calls = Vec::new();
            files.begin(&query,|q| {
                calls.push(q);
                SearchRun::channel(Cancel::new()).1
            });
            let expected = !query.starts_with(['@',':','>']) && !query.trim().is_empty();
            prop_assert_eq!(calls.len(), if expected {3} else {0});
            for q in calls {
                prop_assert_eq!(q.look_in, LookIn::Names);
                prop_assert_eq!(q.text(),query.trim());
                prop_assert!(!q.show_hidden);
            }
        }
    }

    #[test]
    fn home_and_running_groves_only() {
        let (ports, _, _) = fixture();
        ports.groves.set_state(
            &GroveName::parse("work").unwrap(),
            GroveState::Stopped,
            None,
        );
        let mut files = Files::new(ports.roots.clone(), &ports.groves);
        let fs = MemFs::build()
            .file("/home/example/Notes/Name here", FileSpec::text(""))
            .file("/home/example/Notes/content", FileSpec::text("Name"))
            .folder("/home/example/Notes/name folder")
            .file("/home/example/Groves/rust/name", FileSpec::text(""))
            .file("/home/example/Groves/work/name", FileSpec::text(""))
            .file("/home/example/Groves/unknown/name", FileSpec::text(""))
            .finish()
            .unwrap();
        let mut asked = vec![];
        files.begin("name", |q| {
            asked.push(q.under.to_string());
            MemSearch::new(&fs, ports.roots.clone()).search(q)
        });
        assert_eq!(asked, ["/home/example", "/home/example/Groves/rust"]);
        assert!(files.poll());
        assert!(!files.pending());
        let found = results("name", &State::default(), &files, &keys(), None, 0).unwrap();
        assert_eq!(found.targets.len(), 2);
        let first = &found.view.groups[0].entries[0];
        assert!(matches!(&first.chip,Some(Chip::Grove{name,..}) if name.as_str()=="rust"));
        assert_eq!(found.view.groups[1].entries[0].title.as_str(), "Name here");
        assert_eq!(found.view.groups[1].entries[0].marks.ranges(), [(0, 4)]);
    }

    #[test]
    fn missing_recents_and_incomplete_search_are_not_silent() {
        let (ports, mut example, _) = fixture();
        let mut files = Files::new(ports.roots.clone(), &FakeGroves::unavailable());
        example.recents.set_unavailable(true);
        files.recent = Some(recent_files(&example.recents, &example.fs));
        files.begin("cargo", |q| {
            MemSearch::new(&example.fs, ports.roots.clone())
                .cancel_after_hits(1)
                .search(q)
        });
        files.poll();
        assert!(files.status().contains("Not fully searched: /home/example"));
        assert!(files.status().contains("groves"));
        assert!(files.status().contains("Recent files unavailable"));
        let mut cancels = vec![];
        files.begin("new", |_| {
            let cancel = Cancel::new();
            cancels.push(cancel.clone());
            SearchRun::channel(cancel).1
        });
        assert_eq!(cancels.len(), 1);
        files.begin("@", |_| panic!("symbols cannot search files"));
        assert!(cancels[0].is_cancelled());
        assert!(!files.pending() && files.hits.is_empty() && files.incomplete.is_empty());
    }

    #[test]
    fn file_groups_rank_deduplicate_and_navigate_through_recent() {
        let (ports, example, mut files) = fixture();
        files.begin(example.query, |q| {
            MemSearch::new(&example.fs, ports.roots.clone()).search(q)
        });
        files.poll();
        let mut found = results("cargo", &State::default(), &files, &keys(), None, 0).unwrap();
        assert!(found.status.is_empty());
        let titles: Vec<_> = found
            .view
            .groups
            .iter()
            .flat_map(|g| &g.entries)
            .map(|e| e.title.as_str())
            .collect();
        assert_eq!(
            titles,
            [
                "Cargo.lock",
                "Cargo.toml",
                "Cargo.toml",
                "config.toml",
                "cargo-cheatsheet.md"
            ]
        );
        assert_eq!(
            found.view.groups[1].caption.as_ref().unwrap().as_str(),
            "Recent"
        );
        let ids: Vec<_> = found
            .view
            .groups
            .iter()
            .flat_map(|g| &g.entries)
            .map(|e| e.id.clone())
            .collect();
        assert_eq!(found.view.selected.as_ref(), Some(&ids[0]));
        for i in 0..=5 {
            found.step(true);
            assert_eq!(found.view.selected.as_ref(), Some(&ids[(i + 1).min(4)]));
        }
        assert!(
            matches!(found.activate(&ids[4],Open::Here),Some(Ok(Target::File(file))) if file.path.to_string()=="/home/example/Notes/cargo-cheatsheet.md")
        );
        let mut refreshed = results("cargo", &State::default(), &files, &keys(), None, 0).unwrap();
        refreshed.keep_selection(&found);
        assert_eq!(refreshed.view.selected, found.view.selected);
        assert!(
            matches!(found.activate(&ids[4], Open::Beside), Some(Ok(Target::File(file))) if file.path.to_string()=="/home/example/Notes/cargo-cheatsheet.md")
        );
        for _ in 0..6 {
            found.step(false);
        }
        assert_eq!(found.view.selected.as_ref(), Some(&ids[0]));
    }

    #[test]
    fn prefixes_select_the_current_outline_valid_lines_or_commands_only() {
        let (_, _, files) = fixture();
        let (note, id) = fixtures::lisbon().unwrap();
        let headings = Outline::from_markdown(fixtures::LISBON_TEXT).unwrap();
        let target = |q| {
            let found = results(q, &note, &files, &keys(), Some(&headings), 31).unwrap();
            found.targets.get(found.view.selected.as_ref()?).cloned()
        };
        assert_eq!(target("Lisbon"), Some(Target::Tab(id)));
        assert_eq!(
            target("@days"),
            Some(Target::Jump(Caret {
                line: NonZeroU32::new(17).unwrap(),
                ..Caret::default()
            }))
        );
        assert_eq!(
            target(":0031"),
            Some(Target::Jump(Caret {
                line: NonZeroU32::new(31).unwrap(),
                ..Caret::default()
            }))
        );
        for input in [
            ":",
            ":-1",
            ":0",
            ":32",
            ":1.1",
            ":21474836470",
            "@cargo",
            ">Lisbon",
        ] {
            assert_eq!(target(input), None);
        }
        let (rust, _) = fixtures::rust_code().unwrap();
        let WindowView::Documents { strip, .. } = view(&rust).unwrap() else {
            panic!("no document")
        };
        let outline = Outline::for_strip(fixtures::RUST_CODE_TEXT, &strip).unwrap();
        let found = results("@apply", &rust, &files, &keys(), Some(&outline), 150).unwrap();
        assert!(
            matches!(found.targets[found.view.selected.as_ref().unwrap()],Target::Jump(at) if at.line.get()==15 && at.column.get()==5)
        );
    }
}
