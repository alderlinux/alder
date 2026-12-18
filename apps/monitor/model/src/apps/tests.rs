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
    c.expanded.clear();
    c.search("RUSTC".into());
    let v = table(&r, &c);
    assert_eq!(v.table.rows.len(), 1);
    assert_eq!(v.table.rows[0].children.len(), 1);
    assert!(v.table.rows[0].expanded);
    c.toggle(GroupKey::Grove(GroveKey::new("rust")));
    assert!(!table(&r, &c).table.rows[0].expanded);
    c.search(String::new());
    assert!(table(&r, &c).table.rows.iter().all(|g| !g.expanded));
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
    assert!(table(&r, &c).table.rows.is_empty());
    c.search("worker".into());
    let group = &table(&r, &c).table.rows[0];
    assert_eq!(group.children.len(), 2);
    assert!(
        group
            .children
            .iter()
            .all(|c| c.title.as_str() == "worker" && !c.label.as_str().contains("private"))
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
