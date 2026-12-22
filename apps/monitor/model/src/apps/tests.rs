use super::*;
use crate::{fixtures, overview};
use groves_core::{
    fake::{FakeGroves, Request},
    kernel::GroveName,
    port::Row,
};

fn table(r: &Readings, choices: &Choices) -> View {
    overview(r).apps.unwrap().view(choices).unwrap()
}

fn rust() -> Choices {
    let mut choices = Choices::default();
    choices.toggle(GroupKey::Grove(GroveKey::new("rust")));
    choices
}

#[test]
fn full_account_includes_background_apps_and_keeps_cgroup_limits_separate() {
    let r = fixtures::apps_rust_open().unwrap();
    let apps = overview(&r).apps.unwrap();
    assert!(
        apps.summary
            .contains("8 apps   ·   2 groves running, 2 stopped   ·   214 processes")
    );
    let v = apps.view(&rust()).unwrap();
    assert_eq!(v.table.rows.len(), 11);
    let group = &v.table.rows[0];
    assert_eq!(group.row.title.as_str(), "rust");
    assert_eq!(v.footers[&group.row.id].processes, Some(16));
    assert_eq!(
        group.row.figures[0].sub.as_ref().unwrap().as_str(),
        "6 of 6 cores"
    );
    assert_eq!(
        group.row.figures[1].sub.as_ref().unwrap().as_str(),
        "of 8 GB"
    );
    assert_eq!(group.row.figures[2].text.as_str(), "38 MB/s");
    let child = &group.children[0];
    assert_eq!(child.title.as_str(), "rustc ×8");
    assert_eq!(child.figures[0].text.as_str(), "47.2%");
    assert_eq!(child.figures[1].text.as_str(), "3.4 GB");
    assert_eq!(child.figures[2].text.as_str(), "36 MB/s");
    assert_eq!(child.figures[3].text.as_str(), "—");
}

#[test]
fn sort_and_search_follow_groups_not_positions() {
    let r = fixtures::apps_rust_open().unwrap();
    let mut c = rust();
    for (index, name) in ["rust", "rust", "rust", "Chrome"].into_iter().enumerate() {
        c = rust();
        if index != 0 {
            c.sort(Some(index));
        }
        let v = table(&r, &c);
        assert_eq!(v.table.rows[0].row.title.as_str(), name);
        c.sort(Some(index));
        let v = table(&r, &c);
        assert!(!v.table.sort.unwrap().descending);
        assert_eq!(
            v.table
                .rows
                .iter()
                .find(|g| g.expanded)
                .unwrap()
                .row
                .title
                .as_str(),
            "rust"
        );
        assert_ne!(v.table.rows[0].row.figures[index].text.as_str(), "—");
    }
    c.sort(None);
    assert_eq!(table(&r, &c).table.rows[0].row.title.as_str(), "Calendar");
}

#[test]
fn search_groups_what_it_finds_and_marks_the_letters() {
    let r = fixtures::end_waiting_parts().unwrap().0;
    let mut c = Choices::default();
    c.search(" RUST ".into());
    let v = table(&r, &c);
    assert!(v.table.rows.is_empty() && v.footers.is_empty());
    let found = v.search.unwrap();
    let [grove] = &found.groups[..] else {
        panic!("one grove");
    };
    assert_eq!((grove.row.title.as_str(), grove.mark), ("rust", (0, 4)));
    assert_eq!(grove.row.figures.len(), 2);
    assert_eq!(
        grove.row.detail.as_ref().unwrap().as_str(),
        "16 processes · 6 of 6 cores · 5.1 GB"
    );
    let names: Vec<_> = found
        .processes
        .iter()
        .map(|h| h.row.title.as_str())
        .collect();
    assert_eq!(names, ["rustc", "rust-analyzer"]);
    let rustc = &found.processes[0];
    assert!(
        rustc
            .row
            .detail
            .as_ref()
            .unwrap()
            .as_str()
            .starts_with("×8 · in rust")
    );
    // End from a result names the same processes as End in the tree.
    assert_eq!(v.ends[&rustc.row.id].processes.len(), 8);
    assert!(v.ends[&grove.row.id].processes.is_empty());
    assert_eq!(found.footer, "1 grove, 2 processes match “RUST”");
    assert!(found.empty.is_none());
    c.show(grove.key.clone());
    let v = table(&r, &c);
    assert!(v.search.is_none());
    assert_eq!(selected(&v), Some(&grove.key));
    assert!(v.table.rows.iter().any(|g| g.expanded));
}

#[test]
fn a_process_is_found_by_its_folder_and_says_which() {
    let mut r = fixtures::end_waiting_parts().unwrap().0;
    let everyone_in = |r: &Readings, path: &str| {
        r.processes
            .records()
            .iter()
            .map(|p| (p.process, std::path::PathBuf::from(path)))
            .collect()
    };
    let search = |r: &Readings, query: &str| {
        let mut c = Choices::default();
        c.search(query.into());
        table(r, &c).search.unwrap()
    };
    r.folders = everyone_in(&r, "/var/home/rowan/code/Orchard");
    let found = search(&r, "orchard");
    // The folder is a process's, never a group's.
    assert!(found.groups.is_empty());
    assert!(!found.processes.is_empty());
    for hit in &found.processes {
        assert_eq!(hit.mark, (0, 0));
        let detail = hit.row.detail.as_ref().unwrap().as_str();
        assert!(detail.contains("~/code/Orchard"), "{detail}");
    }
    // The home folder's own name and the root are no one's folder.
    assert!(search(&r, "rowan").processes.is_empty());
    for path in ["/var/home/rowan", "/"] {
        r.folders = everyone_in(&r, path);
        assert!(search(&r, "/").processes.is_empty(), "{path}");
    }
}

#[test]
fn nothing_found_says_what_was_searched() {
    let r = fixtures::apps_rust_open().unwrap();
    let mut c = Choices::default();
    c.search("<b>&zz".into());
    let found = table(&r, &c).search.unwrap();
    assert_eq!(found.footer, "0 matches");
    let empty = found.empty.unwrap();
    assert_eq!(empty.title.as_str(), "Nothing matches “<b>&zz”");
    // Scattered letters are no match.
    c.search("rsc".into());
    assert!(table(&r, &c).search.unwrap().processes.is_empty());
}

#[test]
fn a_result_follows_its_processes_not_its_position() {
    use alder_proc::ProcSnapshot;
    let mut r = fixtures::end_waiting_parts().unwrap().0;
    let mut c = Choices::default();
    c.search("rust-analyzer".into());
    let target = |r: &Readings| {
        let v = table(r, &c);
        let hit = v.search.as_ref()?.processes.first()?;
        Some(v.ends[&hit.row.id].clone())
    };
    let before = target(&r).unwrap();
    // The process exits and another takes its pid.
    let mut records = r.processes.records().to_vec();
    let old = before.processes[0].0;
    let new = records.iter_mut().find(|p| p.process == old).unwrap();
    new.process = alder_proc::ProcessRef::new(old.pid, alder_proc::StartTime::new(99));
    let new = new.process;
    let detail = r.details[&old];
    r.details.insert(new, detail);
    r.processes = ProcSnapshot::new(r.processes.at(), records).unwrap();
    let after = target(&r).unwrap();
    assert_eq!(after.row, before.row);
    assert!(!after.processes.iter().any(|p| p.0 == old));
}

#[test]
fn missing_counters_drop_the_network_column_not_the_process() {
    let r = fixtures::overview_building().unwrap();
    let v = table(&r, &rust());
    assert_eq!(v.table.columns.len(), 3);
    assert_eq!(v.table.rows[0].children[0].figures[2].text.as_str(), "—");
    let mut r = fixtures::apps_rust_open().unwrap();
    r.previous_processes = None;
    r.previous_cgroups = None;
    let v = table(&r, &rust());
    assert_eq!(v.table.columns.len(), 3);
    let row = &v.table.rows.iter().find(|g| g.expanded).unwrap().children[0];
    assert_eq!(row.figures[0].text.as_str(), "—");
    assert_ne!(row.figures[1].text.as_str(), "—");
}

#[test]
fn one_unreadable_worker_or_counter_reset_does_not_become_a_partial_disk_total() {
    use alder_proc::{Bytes, ProcSnapshot};
    let mut r = fixtures::apps_rust_open().unwrap();
    let mut records = r.processes.records().to_vec();
    let worker = records
        .iter_mut()
        .find(|p| p.command.as_str() == "rustc")
        .unwrap();
    worker.usage.read = None;
    r.processes = ProcSnapshot::new(r.processes.at(), records).unwrap();
    let group = &table(&r, &rust()).table.rows[0];
    assert_eq!(group.children[0].figures[2].text.as_str(), "—");
    assert_eq!(group.row.figures[2].text.as_str(), "38 MB/s");
    let rust_path = &r.groves.running[&GroveKey::new("rust")].cgroup;
    let previous = r
        .previous_cgroups
        .as_mut()
        .unwrap()
        .cgroups
        .iter_mut()
        .find(|c| &c.path == rust_path)
        .unwrap();
    previous.usage.read = Some(Bytes::new(39_000_000));
    let group = &table(&r, &rust()).table.rows[0];
    assert_eq!(group.row.figures[2].text.as_str(), "—");
    assert_eq!(group.row.figures[0].text.as_str(), "50%");
}

#[test]
fn process_arguments_do_not_become_searchable_or_merge_distinct_commands() {
    let mut r = fixtures::apps_rust_open().unwrap();
    let mut records = r.processes.records().to_vec();
    let mut workers = records.iter_mut().filter(|p| p.command.as_str() == "rustc");
    for arg in ["private-a", "private-b"] {
        workers.next().unwrap().command =
            alder_proc::Command::new(&format!("/usr/bin/worker {arg}"));
    }
    r.processes = alder_proc::ProcSnapshot::new(r.processes.at(), records).unwrap();
    let mut c = Choices::default();
    c.search("private".into());
    assert!(table(&r, &c).search.unwrap().processes.is_empty());
    c.search("worker".into());
    let found = table(&r, &c).search.unwrap().processes;
    assert_eq!(found.len(), 2);
    assert!(
        found
            .iter()
            .all(|h| h.row.title.as_str() == "worker" && !h.row.label.as_str().contains("private"))
    );
}

#[test]
fn only_running_groves_receive_a_stop_request() {
    let port = FakeGroves::new(
        "/Groves",
        &[Row {
            name: "rust".into(),
            image: "fedora".into(),
            state: "running".into(),
            updates: -1,
            is_default: false,
        }],
    );
    let key = GroveKey::new("rust");
    stop(&port, &key).unwrap();
    assert!(stop(&port, &key).is_err());
    assert!(stop(&port, &GroveKey::new("work")).is_err());
    assert_eq!(
        port.requests()
            .iter()
            .filter(|q| matches!(q, Request::Stop(_)))
            .cloned()
            .collect::<Vec<_>>(),
        [Request::Stop(GroveName::parse("rust").unwrap())]
    );
    let mut r = fixtures::apps_rust_open().unwrap();
    fixtures::after_stop(&mut r, &key).unwrap();
    assert_eq!(r.processes.records().len(), 198);
    assert!(table(&r, &rust()).footers.is_empty());
    fixtures::after_stop(&mut r, &GroveKey::new("work")).unwrap();
    assert!(overview(&r).apps.unwrap().summary.contains("4 stopped"));
}

fn grove(name: &str) -> MonitorDoor {
    MonitorDoor::Grove(GroveName::parse(name).unwrap())
}

fn app(id: &str) -> MonitorDoor {
    MonitorDoor::App(alder_domain::AppId::parse(id).unwrap())
}

fn selected(view: &View) -> Option<&GroupKey> {
    view.table.selected.as_ref().map(|id| &view.keys[id])
}

#[test]
fn cold_door_waits_for_the_first_partition_and_the_latest_request_wins() {
    let apps = overview(&fixtures::apps_rust_open().unwrap()).apps.unwrap();
    let mut choices = Choices::default();
    choices.step(Event::Open(app("chrome")));
    choices.step(Event::Sample(None));
    choices.step(Event::Open(grove("rust")));
    assert!(choices.pending());
    let key = GroupKey::Grove(GroveKey::new("rust"));
    assert_eq!(choices.step(Event::Sample(Some(&apps))), Some(key.clone()));
    assert!(!choices.pending());
    let view = apps.view(&choices).unwrap();
    assert_eq!(selected(&view), Some(&key));
    let id = view.table.selected.as_ref().unwrap();
    let group = view.table.rows.iter().find(|r| &r.row.id == id).unwrap();
    assert!(group.expanded && !group.children.is_empty());
    assert_eq!(view.footers[id].processes, Some(16));
    choices.toggle(key.clone());
    assert_eq!(choices.step(Event::Sample(Some(&apps))), None);
    assert!(!choices.expanded.contains(&key));
    for _ in 0..2 {
        choices.step(Event::Open(grove("rust")));
        choices.step(Event::Sample(Some(&apps)));
        assert!(choices.expanded.contains(&key));
    }
}

#[test]
fn stopped_missing_and_lookalike_targets_leave_no_selection_or_future_request() {
    let mut r = fixtures::apps_rust_open().unwrap();
    let running = overview(&r).apps.unwrap();
    let mut choices = Choices::default();
    for missing in [
        grove("docs"),
        grove("missing"),
        grove("rustc"),
        app("rust"),
        app("Chrome"),
        app("VS Code"),
        app("System"),
    ] {
        choices.step(Event::Open(app("chrome")));
        choices.step(Event::Sample(Some(&running)));
        assert!(selected(&running.view(&choices).unwrap()).is_some());
        choices.step(Event::Open(missing));
        assert_eq!(choices.step(Event::Sample(Some(&running))), None);
        assert!(!choices.pending());
        assert_eq!(selected(&running.view(&choices).unwrap()), None);
    }
    choices.step(Event::Open(grove("rust")));
    choices.step(Event::Sample(Some(&running)));
    fixtures::after_stop(&mut r, &GroveKey::new("rust")).unwrap();
    let stopped = overview(&r).apps.unwrap();
    choices.step(Event::Sample(Some(&stopped)));
    assert_eq!(selected(&stopped.view(&choices).unwrap()), None);
    choices.step(Event::Open(grove("rust")));
    choices.step(Event::Sample(Some(&stopped)));
    choices.step(Event::Sample(Some(&running)));
    assert_eq!(selected(&running.view(&choices).unwrap()), None);
}

proptest::proptest! {
    #[test]
    fn app_door_ignores_labels_positions_and_filters(label in "[a-zA-Z ]{1,24}", column in 0usize..4, reverse in proptest::bool::ANY) {
        let mut r = fixtures::apps_rust_open().unwrap();
        for entry in r.apps.values_mut() {
            entry.name = Text::new(&label);
        }
        let apps = overview(&r).apps.unwrap();
        let mut choices = Choices::default();
        choices.search("rustc".into());
        choices.sort(Some(column));
        if reverse { choices.sort(Some(column)); }
        choices.step(Event::Open(app("vscode.desktop")));
        choices.step(Event::Sample(Some(&apps)));
        assert!(choices.query().is_empty());
        let key = GroupKey::App(AppKey::new("vscode"));
        let view = apps.view(&choices).unwrap();
        assert_eq!(selected(&view), Some(&key));
        assert_eq!(view.table.sort.unwrap().column, column);
        assert!(!choices.expanded.contains(&key));
        choices.sort(None);
        assert_eq!(selected(&apps.view(&choices).unwrap()), Some(&key));
    }
}

#[test]
fn end_is_offered_for_apps_and_processes_never_for_a_grove_system_or_its_init() {
    let (r, _) = crate::fixtures::end_waiting_parts().unwrap();
    let apps = overview(&r).apps.unwrap();
    let mut choices = Choices::default();
    choices.toggle(GroupKey::Grove(GroveKey::new("rust")));
    let view = apps.view(&choices).unwrap();
    for row in &view.table.rows {
        let target = &view.ends[&row.row.id];
        let app = matches!(target.row.group, GroupKey::App(_));
        assert_eq!(!target.processes.is_empty(), app, "{}", target.title);
    }
    let children: Vec<_> = view
        .table
        .rows
        .iter()
        .flat_map(|r| &r.children)
        .map(|c| &view.ends[&c.id])
        .collect();
    assert!(
        children
            .iter()
            .any(|t| t.title == "rustc ×8" && t.processes.len() == 8)
    );
    // The first process of the grove without a parent inside it is its init.
    let rust = &r.groves.running[&GroveKey::new("rust")].cgroup;
    let init = r
        .processes
        .records()
        .iter()
        .find(|p| p.cgroup.starts_with(rust))
        .unwrap()
        .process;
    assert!(
        children
            .iter()
            .all(|t| t.processes.iter().all(|p| p.0 != init))
    );
}
