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
    choices.toggle(ProcessGroup::Grove(GroveKey::new("rust")));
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
    r.folders = everyone_in(&r, "/var/home/test/code/Orchard");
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
    assert!(search(&r, "test").processes.is_empty());
    for path in ["/var/home/test", "/"] {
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

fn selected(view: &View) -> Option<&ProcessGroup> {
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
    let key = ProcessGroup::Grove(GroveKey::new("rust"));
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
        let key = ProcessGroup::App(AppKey::new("vscode"));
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
    choices.toggle(ProcessGroup::Grove(GroveKey::new("rust")));
    let view = apps.view(&choices).unwrap();
    for row in &view.table.rows {
        let target = &view.ends[&row.row.id];
        let app = matches!(target.row.group, ProcessGroup::App(_));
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

#[test]
fn stop_bound_stops_confirmed_running_grove_and_refuses_mismatch_churn_and_service_loss() {
    use groves_core::port::{GroveJobs, GroveResources, GroveState, Groves, PortError};
    let port = FakeGroves::new(
        "/Groves",
        &[Row {
            name: "rust".into(),
            image: "registry.fedoraproject.org/fedora-toolbox:45".into(),
            state: "running".into(),
            updates: -1,
            is_default: false,
        }],
    );
    let key = GroveKey::new("rust");
    let name = GroveName::parse("rust").unwrap();
    let dir = crate::Directory::from_port(&port);
    let shown = dir.stop_target(&key).expect("confirmed pin");

    // 1. Identity mismatch (container replaced under same name before stop reaches Groves):
    port.replace_container(&name);
    let err = stop_bound(&port, &dir, &shown).unwrap_err();
    assert!(matches!(err, PortError::Refused(_)), "{err:?}");
    // Replacement grove is still running!
    assert_eq!(port.list().unwrap()[0].state, GroveState::Running);

    // 2. Refresh churn: directory updates to new pin; stale StopTarget is refused locally too.
    let refreshed = crate::Directory::from_port(&port);
    let next = refreshed.stop_target(&key).expect("new pin");
    assert_ne!(next.pin, shown.pin);
    assert!(matches!(
        stop_bound(&port, &refreshed, &shown),
        Err(PortError::Refused(_))
    ));

    // 3. Service loss: unavailable directory or unavailable service refuses without fallback.
    let down = crate::Directory::default();
    assert!(matches!(
        stop_bound(&port, &down, &next),
        Err(PortError::Unavailable(_))
    ));
    let dead = FakeGroves::unavailable();
    assert!(matches!(
        stop_bound(&dead, &refreshed, &next),
        Err(PortError::Unavailable(_))
    ));

    // 4. Updating grove has no stop target.
    port.set_state(&name, GroveState::Updating, None);
    let updating_dir = crate::Directory::from_port(&port);
    assert!(updating_dir.stop_target(&key).is_none());
    port.set_state(&name, GroveState::Running, None);
    let ready_dir = crate::Directory::from_port(&port);
    let confirmed = ready_dir.stop_target(&key).unwrap();

    // 5. Torn snapshot where 64-hex cgroup container ID disagrees with Snapshot pin is rejected.
    let mut resources = port.resources().unwrap();
    resources[0].cgroup = groves_core::port::ContainerCgroup::parse(&format!(
        "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-{}.scope",
        "f".repeat(64)
    ))
    .ok();
    let snap = port.snapshot().unwrap();
    assert!(crate::Directory::join_with_snapshot(port.list().unwrap(), resources, &snap).is_none());

    // 6. Confirmed exact identity succeeds through StopJob.
    stop_bound(&port, &ready_dir, &confirmed).unwrap();
    assert_eq!(port.list().unwrap()[0].state, GroveState::Stopped);
}

proptest::proptest! {
    #[test]
    fn stop_bound_never_targets_a_replaced_grove_across_churn_and_service_loss(
        ops in proptest::collection::vec(0u8..6, 1..40)
    ) {
        use groves_core::port::{GroveState, Groves};
        let port = FakeGroves::new(
            "/Groves",
            &[Row {
                name: "rust".into(),
                image: "registry.fedoraproject.org/fedora-toolbox:45".into(),
                state: "running".into(),
                updates: -1,
                is_default: false,
            }],
        );
        let key = GroveKey::new("rust");
        let name = GroveName::parse("rust").unwrap();
        let mut dir = crate::Directory::from_port(&port);
        let mut stale: Option<StopTarget> = dir.stop_target(&key);
        let mut down = false;
        for op in ops {
            match op {
                // Replace container under same name (churn).
                0 => {
                    port.replace_container(&name);
                    if port.list().unwrap()[0].state != GroveState::Running {
                        port.set_state(&name, GroveState::Running, None);
                    }
                }
                // Refresh directory from service (when up).
                1 => {
                    if !down {
                        dir = crate::Directory::from_port(&port);
                        if stale.is_none() {
                            stale = dir.stop_target(&key);
                        }
                    }
                }
                // Service loss.
                2 => {
                    down = true;
                    dir = crate::Directory::default();
                }
                // Service recovery.
                3 => {
                    down = false;
                    dir = crate::Directory::from_port(&port);
                }
                // Attempt stop with stale (possibly pre-replacement) StopTarget.
                4 => {
                    if let Some(target) = &stale {
                        let live_pin = groves_core::port::GroveJobs::snapshot(&port)
                            .ok()
                            .and_then(|s| s.row(&name).and_then(|r| r.pin.clone()));
                        let live_running = port.list().unwrap()[0].state == GroveState::Running;
                        let dead = FakeGroves::unavailable();
                        let res = if down {
                            stop_bound(&dead, &dir, target)
                        } else {
                            stop_bound(&port, &dir, target)
                        };
                        if res.is_ok() {
                            proptest::prop_assert!(!down);
                            proptest::prop_assert!(live_running);
                            proptest::prop_assert_eq!(live_pin.as_ref(), Some(&target.pin));
                            let shown = dir.stop_target(&key);
                            proptest::prop_assert_eq!(shown.as_ref(), Some(target));
                        }
                    }
                }
                // Restart stopped grove so churn can continue.
                _ => {
                    port.set_state(&name, GroveState::Running, None);
                }
            }
        }
    }
}

#[test]
fn apps_groves_down_fixture_shows_banner_other_row_and_omits_grove_counts() {
    let state = fixtures::named("apps-groves-down").unwrap();
    let readings = state.readings.unwrap();
    let page = overview(&readings);
    // Sidebar removes running grove counts when Groves is down.
    assert_eq!(
        page.sidebar.as_ref().unwrap().sections()[0].rows[1].trailing,
        alder_view::Trailing::None
    );
    let apps = page.apps.unwrap();
    assert!(apps.groves_unavailable);
    assert!(apps.summary.contains("Groves not running"));
    assert!(!apps.summary.contains("groves running"));
    let view = apps.view(&Choices::default()).unwrap();
    let banner = view.banner.as_ref().expect("Groves-down banner");
    assert_eq!(banner.tone, Tone::Danger);
    assert_eq!(banner.title.as_str(), "Groves isn’t running");
    assert_eq!(banner.actions[0].id.as_str(), "open-groves");
    assert_eq!(banner.actions[0].text.as_str(), "Open Groves");
    // Top row by CPU is "Other" with "Not named" warn pill and no limits or stale grove names.
    let other = &view.table.rows[0];
    assert_eq!(view.keys[&other.row.id], ProcessGroup::Other);
    assert_eq!(other.row.title.as_str(), "Other");
    assert!(matches!(
        &other.row.chip,
        Some(Chip::Pill { tone: Tone::Warn, text }) if text.as_str() == "Not named"
    ));
    assert_eq!(
        other.row.detail.as_ref().unwrap().as_str(),
        "16 + 4 processes in containers · limits unknown"
    );
    assert_eq!(other.row.figures[0].text.as_str(), "50.8%");
    assert_eq!(other.row.figures[1].text.as_str(), "5.9 GB");
    assert_eq!(other.row.figures[2].text.as_str(), "38 MB/s");
    assert_eq!(other.row.figures[3].text.as_str(), "412 KB/s");
    assert!(other.row.figures.iter().all(|f| f.sub.is_none()));
    assert!(view.footers.is_empty());
    assert!(view.ends[&other.row.id].processes.is_empty());
    // Host apps remain visible.
    assert!(
        view.table
            .rows
            .iter()
            .any(|r| r.row.title.as_str() == "Chrome")
    );
    assert!(
        view.table
            .rows
            .iter()
            .any(|r| r.row.title.as_str() == "VS Code")
    );
    // No stale grove rows exist.
    assert!(
        view.keys
            .values()
            .all(|k| !matches!(k, ProcessGroup::Grove(_)))
    );

    // A successful empty list is NOT a failed lookup: no banner, counts stay present.
    let mut empty_groves = fixtures::apps_rust_open().unwrap();
    empty_groves.groves = crate::Directory::join(vec![], vec![]).unwrap();
    let empty_page = overview(&empty_groves);
    let empty_apps = empty_page.apps.unwrap();
    assert!(!empty_apps.groves_unavailable);
    assert!(empty_apps.summary.contains("0 groves running, 0 stopped"));
    assert!(
        empty_apps
            .view(&Choices::default())
            .unwrap()
            .banner
            .is_none()
    );
}

#[test]
fn groves_loss_and_recovery_preserves_valid_selection_and_sort_without_restart() {
    let mut connected = fixtures::apps_rust_open().unwrap();
    let old_rust = connected.groves.running[&GroveKey::new("rust")]
        .cgroup
        .clone();
    let new_rust = alder_proc::CgroupPath::parse(&format!(
        "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-{}.scope",
        "c".repeat(64)
    ))
    .unwrap();
    connected
        .groves
        .running
        .get_mut(&GroveKey::new("rust"))
        .unwrap()
        .cgroup = new_rust.clone();
    fn remap_procs(
        snap: &alder_proc::ProcSnapshot,
        old_rust: &alder_proc::CgroupPath,
        new_rust: &alder_proc::CgroupPath,
    ) -> alder_proc::ProcSnapshot {
        alder_proc::ProcSnapshot::new(
            snap.at(),
            snap.records()
                .iter()
                .map(|p| ProcRecord {
                    cgroup: if &p.cgroup == old_rust {
                        new_rust.clone()
                    } else {
                        p.cgroup.clone()
                    },
                    ..p.clone()
                })
                .collect(),
        )
        .unwrap()
    }
    connected.processes = remap_procs(&connected.processes, &old_rust, &new_rust);
    connected.previous_processes = connected
        .previous_processes
        .as_ref()
        .map(|prev| remap_procs(prev, &old_rust, &new_rust));

    let mut choices = Choices::default();
    choices.sort(Some(1)); // Memory descending
    choices.sort(Some(1)); // Memory ascending
    choices.step(Event::Open(app("chrome")));
    let apps_up = overview(&connected).apps.unwrap();
    assert_eq!(
        choices.step(Event::Sample(Some(&apps_up))),
        Some(ProcessGroup::App(AppKey::new("chrome")))
    );
    let view_up = apps_up.view(&choices).unwrap();
    assert!(view_up.banner.is_none());
    assert_eq!(
        selected(&view_up),
        Some(&ProcessGroup::App(AppKey::new("chrome")))
    );
    assert_eq!(view_up.table.sort.unwrap().column, 1);
    assert!(!view_up.table.sort.unwrap().descending);

    // Disconnect Groves without restart.
    let mut disconnected = connected.clone();
    disconnected.groves = crate::Directory::default();
    let apps_down = overview(&disconnected).apps.unwrap();
    choices.step(Event::Sample(Some(&apps_down)));
    let view_down = apps_down.view(&choices).unwrap();
    assert!(view_down.banner.is_some());
    assert!(view_down.keys.values().any(|k| *k == ProcessGroup::Other));
    assert!(
        view_down
            .keys
            .values()
            .all(|k| !matches!(k, ProcessGroup::Grove(_)))
    );
    // Selection and sort on Chrome survived disconnect!
    assert_eq!(
        selected(&view_down),
        Some(&ProcessGroup::App(AppKey::new("chrome")))
    );
    assert_eq!(view_down.table.sort.unwrap().column, 1);
    assert!(!view_down.table.sort.unwrap().descending);

    // Recover Groves without restart.
    let apps_back = overview(&connected).apps.unwrap();
    choices.step(Event::Sample(Some(&apps_back)));
    let view_back = apps_back.view(&choices).unwrap();
    assert!(view_back.banner.is_none());
    assert!(
        view_back
            .keys
            .values()
            .any(|k| *k == ProcessGroup::Grove(GroveKey::new("rust")))
    );
    assert_eq!(
        selected(&view_back),
        Some(&ProcessGroup::App(AppKey::new("chrome")))
    );
    assert_eq!(view_back.table.sort.unwrap().column, 1);
    assert!(!view_back.table.sort.unwrap().descending);
}

proptest::proptest! {
    /// MN4: With Groves unreachable, every process belongs to exactly one group,
    /// unambiguously identified container processes are in "Other", unknown cgroup
    /// shapes are never guessed from names, and the groups sum to the snapshot
    /// through disconnect, churn and recovery.
    #[test]
    fn mn4_groves_down_counts_all_through_disconnect_churn_and_recovery(
        specs in proptest::collection::vec((0u8..10, 0u64..100_000, 0u64..10_000_000), 1..40),
        churn in proptest::collection::vec((0u8..10, 0u64..100_000, 0u64..10_000_000), 0..20),
    ) {
        use alder_proc::{
            Bytes, CgroupPath, Command as ProcCmd, CpuMicros, Millis, ProcSnapshot, StartTime,
            Usage,
        };
        let rust_hex = "a".repeat(64);
        let work_hex = "b".repeat(64);
        let stray_hex = "d".repeat(64);
        let rust_cg = CgroupPath::parse(&format!(
            "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-{rust_hex}.scope"
        ))
        .unwrap();
        let work_cg = CgroupPath::parse(&format!(
            "/user.slice/user-1000.slice/user@1000.service/user.slice/{work_hex}"
        ))
        .unwrap();
        let stray_cg = CgroupPath::parse(&format!(
            "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-{stray_hex}.scope"
        ))
        .unwrap();
        let app_cg = CgroupPath::parse(
            "/user.slice/user-1000.slice/user@1000.service/app.slice/app-gnome-chrome-42.scope",
        )
        .unwrap();

        let cgroup_for = |kind: u8| -> CgroupPath {
            match kind {
                // Known systemd grove container (and child /container).
                0 => rust_cg.clone(),
                1 => CgroupPath::parse(&format!("{rust_cg}/container")).unwrap(),
                // Known cgroupfs grove container.
                2 => work_cg.clone(),
                // Non-grove Podman container.
                3 => stray_cg.clone(),
                // App scope nested inside a container: container must win.
                4 => CgroupPath::parse(&format!("{rust_cg}/app-gnome-chrome-99.scope")).unwrap(),
                // Host app scope.
                5 => app_cg.clone(),
                // Unknown / non-container shapes (must NEVER be guessed as container or grove):
                6 => CgroupPath::parse(&format!(
                    "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-conmon-{rust_hex}.scope"
                ))
                .unwrap(),
                7 => CgroupPath::parse(
                    "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-rust.scope",
                )
                .unwrap(),
                8 => CgroupPath::parse("/groves/rust").unwrap(),
                _ => CgroupPath::parse("/system.slice/foo.service").unwrap(),
            }
        };

        let make_records = |items: &[(u8, u64, u64)], base_pid: u32| -> Vec<ProcRecord> {
            items
                .iter()
                .enumerate()
                .map(|(idx, &(kind, cpu, mem))| ProcRecord {
                    process: ProcessRef::new(
                        Pid::new(base_pid + u32::try_from(idx).unwrap()),
                        StartTime::new(1),
                    ),
                    parent: None,
                    command: ProcCmd::new("worker"),
                    cgroup: cgroup_for(kind),
                    usage: Usage {
                        cpu: CpuMicros::new(cpu),
                        memory: Bytes::new(mem),
                        ..Usage::ZERO
                    },
                })
                .collect()
        };

        let mut base = fixtures::overview_building().unwrap();
        base.apps.clear();
        base.apps.insert(
            AppKey::new("chrome"),
            crate::App {
                scopes: BTreeSet::from([app_cg.clone()]),
                name: Text::new("Chrome"),
                icon: None,
                desktop_icon: None,
                windows: None,
                tabs: None,
            },
        );
        base.groves
            .running
            .get_mut(&GroveKey::new("rust"))
            .unwrap()
            .cgroup = rust_cg.clone();
        base.groves
            .running
            .get_mut(&GroveKey::new("work"))
            .unwrap()
            .cgroup = work_cg.clone();
        let connected_dir = base.groves.clone();

        // Phase 1: Connected -> Phase 2: Disconnect + churn -> Phase 3: Recovery + churn.
        let phases = [
            (true, make_records(&specs, 1)),
            (
                false,
                make_records(&specs, 1)
                    .into_iter()
                    .chain(make_records(&churn, 500))
                    .collect(),
            ),
            (true, make_records(&churn, 500)),
        ];

        for (is_up, records) in phases {
            if records.is_empty() {
                continue;
            }
            let mut r = base.clone();
            r.groves = if is_up {
                connected_dir.clone()
            } else {
                crate::Directory::default()
            };
            r.processes = ProcSnapshot::new(Millis::new(2000), records.clone()).unwrap();
            r.previous_processes = None;
            let partition = r.partition().unwrap();
            // Conservation: every process in exactly one group, sums equal snapshot total.
            proptest::prop_assert_eq!(partition.process_count(), r.processes.records().len());
            proptest::prop_assert_eq!(partition.total(), r.processes.total());
            for proc in r.processes.records() {
                let owners = partition.owners_of(proc.process);
                proptest::prop_assert_eq!(owners.len(), 1);
                let owner = owners[0];
                let is_rust = proc.cgroup.starts_with(&rust_cg);
                let is_work = proc.cgroup.starts_with(&work_cg);
                let is_stray = proc.cgroup.starts_with(&stray_cg);
                let is_app = proc.cgroup == app_cg;
                if is_up {
                    if is_rust {
                        proptest::prop_assert_eq!(owner, &ProcessGroup::Grove(GroveKey::new("rust")));
                    } else if is_work {
                        proptest::prop_assert_eq!(owner, &ProcessGroup::Grove(GroveKey::new("work")));
                    } else if is_stray {
                        proptest::prop_assert_eq!(owner, &ProcessGroup::Other);
                    } else if is_app {
                        proptest::prop_assert_eq!(owner, &ProcessGroup::App(AppKey::new("chrome")));
                    } else {
                        // Unknown cgroup shapes (conmon, libpod-rust.scope, /groves/rust, system.slice)
                        // must never be guessed as a grove or container.
                        proptest::prop_assert_eq!(owner, &ProcessGroup::System);
                    }
                } else {
                    proptest::prop_assert!(!matches!(owner, ProcessGroup::Grove(_)));
                    if is_rust || is_work || is_stray {
                        proptest::prop_assert_eq!(owner, &ProcessGroup::Other);
                    } else if is_app {
                        proptest::prop_assert_eq!(owner, &ProcessGroup::App(AppKey::new("chrome")));
                    } else {
                        proptest::prop_assert_eq!(owner, &ProcessGroup::System);
                    }
                }
            }
            let page = overview(&r);
            let apps = page.apps.unwrap();
            let view = apps.view(&Choices::default()).unwrap();
            proptest::prop_assert_eq!(view.banner.is_some(), !is_up);
            if !is_up {
                let nav = page.sidebar.unwrap();
                proptest::prop_assert_eq!(
                    &nav.sections()[0].rows[1].trailing,
                    &alder_view::Trailing::None
                );
                proptest::prop_assert!(!apps.summary.contains("groves running"));
            }
        }
    }
}
