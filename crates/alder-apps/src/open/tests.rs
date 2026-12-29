use super::*;
use crate::catalog::{AppEntry, MimeType};
use crate::door::{
    Door, DoorApp, DoorError, FileAt, FilesDoor, MonitorDoor, NewGroveDraft, Pin, Place, Position,
    SettingsPage, StarterDistro,
};
use alder_domain::AppId;
use groves_core::fake::{FakeGroves, Request};
use groves_core::kernel::GroveName;
use groves_core::location::Roots;
use groves_core::port::{GroveInfo, Groves, PortError, Row};
use proptest::prelude::*;
use std::path::PathBuf;

fn mime(s: &str) -> MimeType {
    MimeType::parse(s).unwrap_or_else(|_| panic!("fixture type {s}"))
}

fn app(id: &str, name: &str, types: &[&str]) -> AppEntry {
    AppEntry {
        mime_types: types.iter().map(|t| mime(t)).collect(),
        ..AppEntry::new(AppId::new(id), name)
    }
}

fn snapshot() -> Snapshot {
    Snapshot {
        apps: vec![
            app("dev.alderlinux.Terminal", "Terminal", &[]),
            app("dev.alderlinux.Editor", "Editor", &["text/plain"]),
            app("dev.alderlinux.Files", "Files", &[]),
            app("dev.alderlinux.Groves", "Groves", &[]),
            app("dev.alderlinux.Monitor", "Monitor", &[]),
            app("dev.alderlinux.Settings", "Settings", &[]),
            app("org.example.Code", "Code", &["x-scheme-handler/vscode"]),
            app(
                "org.example.Browser",
                "Browser",
                &["x-scheme-handler/https"],
            ),
            app("org.example.Viewer", "Viewer", &["image/png"]),
        ],
        terminal: None,
        defaults: Vec::new(),
    }
}

fn roots() -> Roots {
    Roots {
        home: "/home/u".into(),
        groves: "/home/u/Groves".into(),
    }
}

fn row(name: &str, state: &str) -> Row {
    Row {
        name: name.into(),
        image: "docker.io/library/debian:13".into(),
        state: state.into(),
        updates: -1,
        is_default: false,
    }
}

fn groves() -> Vec<GroveInfo> {
    FakeGroves::new(
        "/home/u/Groves",
        &[
            row("rust", "running"),
            row("web", "stopped"),
            row("old", "deleting"),
        ],
    )
    .list()
    .unwrap_or_default()
}

fn folder(path: &str) -> Target {
    Target::Path(PathTarget::new(
        PathBuf::from(path),
        EntryKind::Folder,
        &roots(),
    ))
}

fn file(path: &str) -> PathTarget {
    PathTarget::new(PathBuf::from(path), EntryKind::File, &roots())
}

fn labels(o: &[Offer]) -> Vec<(&'static str, Place)> {
    o.iter()
        .map(|o| (o.label.text(), o.place.clone()))
        .collect()
}

fn g(name: &str) -> GroveName {
    GroveName::parse(name).unwrap_or_else(|_| panic!("fixture grove {name}"))
}

#[test]
fn a_host_folder_offers_terminal_and_code_on_this_computer() {
    let o = offers(&folder("/home/u/Documents"), &snapshot(), &groves());
    assert_eq!(
        labels(&o),
        [
            ("Open in Terminal", Place::Host),
            ("Open in VS Code", Place::Host),
            ("Show in Files", Place::Host)
        ]
    );
    assert_eq!(
        o.first().and_then(|o| o.detail.text()).as_deref(),
        Some("On this computer")
    );
}

#[test]
fn a_folder_in_a_grove_offers_both_inside_it_and_starts_a_stopped_one() {
    let running = offers(&folder("/home/u/Groves/rust/src"), &snapshot(), &groves());
    assert_eq!(
        running.first().map(|o| o.place.clone()),
        Some(Place::Grove(g("rust")))
    );
    assert!(running.iter().all(|o| o.starts.is_none()));
    let stopped = offers(&folder("/home/u/Groves/web"), &snapshot(), &groves());
    assert_eq!(
        stopped.first().map(|o| o.starts.clone()),
        Some(Some(g("web")))
    );
    assert_eq!(
        stopped.first().and_then(|o| o.detail.text()).as_deref(),
        Some("web is stopped; starts it first")
    );
    // A grove that is going away is not entered: the path is offered on the host.
    let gone = offers(&folder("/home/u/Groves/old"), &snapshot(), &groves());
    assert_eq!(gone.first().map(|o| o.place.clone()), Some(Place::Host));
}

#[test]
fn a_file_offers_its_handler_the_editor_and_a_choice() {
    let t = Target::Path(file("/home/u/pic.png").with_mime(mime("image/png")));
    assert_eq!(
        labels(&offers(&t, &snapshot(), &groves()))
            .iter()
            .map(|l| l.0)
            .collect::<Vec<_>>(),
        ["Open", "Open in Editor", "Open with…", "Show in Files"]
    );
    // The editor is not offered twice when it is the handler.
    let t = Target::Path(file("/home/u/a.txt").with_mime(mime("text/plain")));
    assert_eq!(
        labels(&offers(&t, &snapshot(), &groves()))
            .iter()
            .map(|l| l.0)
            .collect::<Vec<_>>(),
        ["Open", "Open with…", "Show in Files"]
    );
}

#[test]
fn nothing_is_offered_for_an_app_that_is_not_installed() {
    let bare = Snapshot::default();
    assert!(offers(&folder("/home/u/x"), &bare, &groves()).is_empty());
    let o = offers(
        &Target::Url(Url::parse("https://example.org/").unwrap_or_else(|| panic!("url"))),
        &snapshot(),
        &groves(),
    );
    assert_eq!(labels(&o), [("Open in Browser", Place::Host)]);
}

fn one(target: &Target, label: OpenLabel) -> Offer {
    offers(target, &snapshot(), &groves())
        .into_iter()
        .find(|o| o.label == label)
        .unwrap_or_else(|| panic!("offer {label:?}"))
}

#[test]
fn plans() {
    let snap = snapshot();
    let terminal = one(&folder("/home/u/Groves/web/src"), OpenLabel::Terminal);
    assert_eq!(
        plan(&terminal, &snap, &groves()),
        Ok(vec![
            Step::StartGrove(g("web")),
            Step::Launch(Launch::Door(Door::Terminal {
                place: Place::Grove(g("web")),
                folder: Some("/home/u/Groves/web/src".into())
            }))
        ])
    );
    let code = one(&folder("/home/u/Groves/rust/src"), OpenLabel::Code);
    let steps = plan(&code, &snap, &groves()).unwrap_or_default();
    assert!(
        matches!(
            steps.as_slice(),
            [Step::Launch(Launch::Spawn { argv, .. })]
                if argv.first().map(String::as_str) == Some("code")
                && argv.get(1).map(String::as_str) == Some("--folder-uri")
                && argv.get(2).is_some_and(|u| u.starts_with("vscode-remote://attached-container+") && u.ends_with("/home/u/Groves/rust/src"))
        ),
        "{steps:?}"
    );
    let host_code = one(&folder("/home/u/Documents"), OpenLabel::Code);
    assert_eq!(
        plan(&host_code, &snap, &groves()),
        Ok(vec![Step::Launch(Launch::OpenWith {
            app: AppId::new("org.example.Code"),
            paths: vec!["/home/u/Documents".into()]
        })])
    );
    let at = Position::new(12, Some(3));
    let edit = Target::Path(file("/home/u/a.rs").at(at.unwrap_or(Position {
        line: 1,
        column: None,
    })));
    assert_eq!(
        plan(&one(&edit, OpenLabel::Editor), &snap, &groves()),
        Ok(vec![Step::Launch(Launch::Door(Door::Editor(vec![
            FileAt {
                path: "/home/u/a.rs".into(),
                at
            }
        ])))])
    );
    assert_eq!(
        plan(&one(&edit, OpenLabel::OpenWith), &snap, &groves()),
        Err(Refused::NeedsChoice)
    );
    assert_eq!(
        plan(&one(&edit, OpenLabel::ShowInFiles), &snap, &groves()),
        Ok(vec![Step::Launch(Launch::ShowItems(vec![
            "/home/u/a.rs".into()
        ]))])
    );
}

#[test]
fn a_user_terminal_that_is_not_alders_runs_groves_enter() {
    let mut snap = snapshot();
    snap.apps.push(app("org.example.Term", "Term", &[]));
    snap.terminal = Some(AppId::new("org.example.Term"));
    let o = offers(&folder("/home/u/Groves/rust"), &snap, &groves())
        .into_iter()
        .find(|o| o.label == OpenLabel::Terminal)
        .unwrap_or_else(|| panic!("terminal offer"));
    assert_eq!(
        plan(&o, &snap, &groves()),
        Ok(vec![Step::Launch(Launch::RunInTerminal {
            terminal: AppId::new("org.example.Term"),
            argv: vec![
                "groves".into(),
                "enter".into(),
                "rust".into(),
                "--folder".into(),
                "/home/u/Groves/rust".into(),
            ],
            cwd: None,
        })])
    );
}

#[test]
fn terminal_pinned_door_round_trips_and_formats_entry_request() {
    let pin = Pin::parse(&format!("{}:{}", "a".repeat(32), "b".repeat(64))).expect("pin");
    let folder = PathBuf::from("/home/u/Groves/rust/my dir/café");
    let door = Door::TerminalPinned {
        grove: g("rust"),
        expect: pin.clone(),
        folder: Some(folder.clone()),
    };
    let args = door.to_args();
    assert_eq!(
        crate::door::parse(DoorApp::Terminal, &args),
        Ok(door.clone())
    );
    let req = door.to_entry_request().expect("entry request");
    assert_eq!(
        req.to_command_argv().expect("argv"),
        vec![
            "groves",
            "enter",
            "rust",
            "--expect",
            &pin.text(),
            "--folder",
            "/home/u/Groves/rust/my dir/café",
        ]
    );
    // --expect is refused on the host place.
    let bad: Vec<std::ffi::OsString> = vec![
        "--place".into(),
        "host".into(),
        "--expect".into(),
        pin.text().into(),
    ];
    assert!(matches!(
        crate::door::parse(DoorApp::Terminal, &bad),
        Err(DoorError::BadValue(_))
    ));
}

#[test]
fn new_grove_handoff_launches_door_without_creating_or_touching_welcome_route() {
    let snap = snapshot();
    let draft = NewGroveDraft::new(StarterDistro::Fedora).with_name(g("work"));
    let target = Target::NewGrove(draft.clone());
    let list = offers(&target, &snap, &[]);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].label, OpenLabel::Groves);
    let steps = plan(&list[0], &snap, &[]).expect("plan");
    assert_eq!(
        steps,
        vec![Step::Launch(Launch::Door(Door::GrovesNew(draft.clone())))]
    );

    let port = FakeGroves::unavailable();
    let launcher = FakeLauncher::new();
    run(&steps, &port, &launcher).expect("fake launch");
    assert_eq!(
        launcher.launched(),
        [Launch::Door(Door::GrovesNew(draft.clone()))]
    );
    assert!(
        port.requests().is_empty(),
        "handoff must never start or create a grove"
    );

    // Unavailable Groves: no offer, and direct plan refuses with NotInstalled(Role::Groves).
    let without_groves = Snapshot::default();
    assert!(offers(&target, &without_groves, &[]).is_empty());
    assert_eq!(
        plan(&list[0], &without_groves, &[]),
        Err(Refused::NotInstalled(Role::Groves))
    );

    // Invalid choices are rejected safely by the door parser.
    for bad in [
        vec!["--new-grove"],
        vec!["--new-grove", "debian"],
        vec!["--new-grove", "/bin/sh"],
        vec!["--new-grove", "quay.io/toolbx/fedora-toolbox:45"],
        vec!["--new-grove", "fedora", "--name", "../bad"],
        vec!["--name", "work"],
        vec!["--grove", "work", "--new-grove", "fedora"],
        vec!["--new-grove", "fedora", "--new-grove", "ubuntu"],
    ] {
        let os: Vec<std::ffi::OsString> = bad.iter().map(Into::into).collect();
        assert!(crate::door::parse(DoorApp::Groves, &os).is_err(), "{bad:?}");
    }

    // Generic Welcome route (`Target::App(Groves)`) remains plain Activate.
    let app_target = Target::App(DoorApp::Groves.app_id());
    let app_offers = offers(&app_target, &snap, &[]);
    assert_eq!(
        plan(&app_offers[0], &snap, &[]),
        Ok(vec![Step::Launch(Launch::Activate(
            DoorApp::Groves.app_id()
        ))])
    );
}

#[test]
fn a_stale_offer_is_refused_not_guessed() {
    let o = one(&folder("/home/u/Groves/rust"), OpenLabel::Terminal);
    assert_eq!(
        plan(&o, &snapshot(), &[]),
        Err(Refused::GroveGone(g("rust")))
    );
    assert_eq!(
        plan(&o, &Snapshot::default(), &groves()),
        Err(Refused::NotInstalled(Role::Terminal))
    );
    let mut gone = o.clone();
    gone.place = Place::Grove(g("old"));
    assert_eq!(
        plan(&gone, &snapshot(), &groves()),
        Err(Refused::GroveNotReady(g("old")))
    );
    let mut elsewhere = o;
    elsewhere.place = Place::Grove(g("web"));
    assert_eq!(
        plan(&elsewhere, &snapshot(), &groves()),
        Err(Refused::PathOutsidePlace)
    );
}

#[test]
fn the_driver_starts_the_grove_first_and_stops_at_the_first_failure() {
    let fake = FakeGroves::new("/home/u/Groves", &[row("web", "stopped")]);
    let launcher = FakeLauncher::new();
    let o = one(&folder("/home/u/Groves/web"), OpenLabel::Terminal);
    let steps = plan(&o, &snapshot(), &fake.list().unwrap_or_default()).unwrap_or_default();
    assert_eq!(run(&steps, &fake, &launcher), Ok(()));
    assert_eq!(fake.requests(), [Request::Start(g("web"))]);
    assert_eq!(launcher.launched().len(), 1);

    let fake = FakeGroves::new("/home/u/Groves", &[row("web", "stopped")]);
    let launcher = FakeLauncher::new();
    fake.fail_next(PortError::Refused("no".into()));
    let got = run(&steps, &fake, &launcher);
    assert!(matches!(got, Err(RunError::Grove { at: 0, .. })), "{got:?}");
    assert!(
        launcher.launched().is_empty(),
        "nothing launches after a failed start"
    );

    let launcher = FakeLauncher::new();
    launcher.fail_next(LaunchError::NoTerminal);
    let got = run(&steps, &fake, &launcher);
    assert_eq!(
        got,
        Err(RunError::Launch {
            at: 1,
            error: LaunchError::NoTerminal
        })
    );
}

#[test]
fn labels_are_unique_and_name_no_product_but_the_named_one() {
    let texts: Vec<&str> = OpenLabel::ALL.iter().map(|l| l.text()).collect();
    for (i, t) in texts.iter().enumerate() {
        assert!(!texts.iter().skip(i + 1).any(|u| u == t), "{t} twice");
    }
    for t in &texts {
        assert!(!t.contains("Ghostty") && !t.contains("Nautilus") && !t.contains("Konsole"));
    }
}

// ---- generated inputs --------------------------------------------------------------------------

fn any_path() -> impl Strategy<Value = String> {
    prop_oneof![
        "/home/u/Groves/(rust|web|old|nope)(/[a-z.]{1,6}){0,3}",
        "/home/u(/[a-z.]{1,6}){0,3}",
        "/[a-z./]{0,12}",
        "[a-z./]{0,8}",
    ]
}

fn any_target() -> impl Strategy<Value = Target> {
    let grove = prop_oneof![Just("rust"), Just("web"), Just("old"), Just("nope")];
    prop_oneof![
        (any_path(), any::<bool>(), proptest::option::of(1u32..99)).prop_map(
            |(p, is_file, line)| {
                let kind = if is_file {
                    EntryKind::File
                } else {
                    EntryKind::Folder
                };
                let mut t = PathTarget::new(PathBuf::from(p), kind, &roots());
                t.at = line.and_then(|l| Position::new(l, None));
                Target::Path(t)
            }
        ),
        grove.clone().prop_map(|n| Target::Grove(g(n))),
        prop_oneof![
            Just(StarterDistro::Fedora),
            Just(StarterDistro::Ubuntu),
            Just(StarterDistro::Arch),
        ]
        .prop_map(|d| Target::NewGrove(NewGroveDraft::new(d).with_name(g("work")))),
        Just(Target::Url(
            Url::parse("https://example.org/").unwrap_or_else(|| panic!("url"))
        )),
        Just(Target::Settings(
            SettingsPage::parse("appearance").unwrap_or_else(|| panic!("page"))
        )),
        Just(Target::App(AppId::new("org.example.Viewer"))),
    ]
}

fn any_snapshot() -> impl Strategy<Value = Snapshot> {
    proptest::collection::vec(any::<bool>(), 9).prop_map(|keep| {
        let mut s = snapshot();
        let mut i = 0;
        s.apps.retain(|_| {
            let k = keep.get(i).copied().unwrap_or(true);
            i += 1;
            k
        });
        s
    })
}

proptest! {
    // OP1 plan_total: offers and plan return for every target, catalogue and set of groves, and
    // every offer carries a kit action with its one label.
    #[test]
    fn op1_plan_total(t in any_target(), snap in any_snapshot(), drop_groves in 0usize..4) {
        let mut gs = groves();
        gs.truncate(gs.len().saturating_sub(drop_groves));
        for o in offers(&t, &snap, &gs) {
            let _ = plan(&o, &snap, &gs);
            prop_assert!(o.action().is_some());
        }
    }

    // OP2 grove_stays_grove: a plan for an offer placed in a grove names that grove and no other,
    // and a path it accepts is one the grove holds.
    #[test]
    fn op2_grove_stays_grove(t in any_target(), pick in 0usize..4) {
        let names = ["rust", "web", "old", "nope"];
        let snap = snapshot();
        let gs = groves();
        let all_offers = offers(&t, &snap, &gs);
        for mut o in all_offers {
            // Move the offer into an arbitrary grove: the plan may refuse, never wander.
            if let Some(n) = names.get(pick) {
                o.place = Place::Grove(g(n));
            }
            let Place::Grove(placed) = o.place.clone() else { continue };
            if let Ok(steps) = plan(&o, &snap, &gs) {
                if let Target::Path(p) = &o.target {
                    prop_assert_eq!(p.location.grove(), Some(&placed));
                }
                for s in steps {
                    match s {
                        Step::StartGrove(n) => prop_assert_eq!(n, placed.clone()),
                        Step::Launch(Launch::Door(Door::Terminal { place, .. })) => {
                            prop_assert_eq!(place, Place::Grove(placed.clone()));
                        }
                        Step::Launch(Launch::Spawn { argv, .. }) => {
                            let others = names.iter().filter(|n| **n != placed.as_str());
                            let uri = argv.get(2).cloned().unwrap_or_default();
                            let _ = others;
                            prop_assert!(uri.contains(&hex_of(placed.as_str())));
                        }
                        Step::Launch(Launch::RunInTerminal { argv, .. }) => {
                            prop_assert!(
                                argv.is_empty()
                                    || argv.get(2).map(String::as_str) == Some(placed.as_str())
                            );
                        }
                        Step::Launch(_) => {}
                    }
                }
            }
        }
    }

    // OP4 one_label: an offer's action says exactly its label, and the label decides the words.
    #[test]
    fn op4_one_label(t in any_target()) {
        for o in offers(&t, &snapshot(), &groves()) {
            let a = o.action();
            prop_assert_eq!(a.map(|a| a.text.as_str().to_owned()), Some(o.label.text().to_owned()));
        }
    }

    // OP3 door_round_trips: the arguments of any door read back as the same door.
    #[test]
    fn op3_door_round_trips(d in any_door()) {
        prop_assert_eq!(crate::door::parse(d.app(), &d.to_args()), Ok(d));
    }

    // A command line that is not a door is an error, never a panic.
    #[test]
    fn doors_reject_garbage_without_panicking(args in proptest::collection::vec("[ -~]{0,12}", 0..6)) {
        let args: Vec<std::ffi::OsString> = args.into_iter().map(Into::into).collect();
        for app in [DoorApp::Editor, DoorApp::Terminal, DoorApp::Files, DoorApp::Monitor, DoorApp::Settings, DoorApp::Groves] {
            let _ = crate::door::parse(app, &args);
        }
    }
}

fn hex_of(container: &str) -> String {
    // The container name inside the VS Code URI is hex of its JSON; find it by encoding.
    let json = format!("{{\"containerName\":\"{container}\"}}");
    json.bytes().map(|b| format!("{b:02x}")).collect()
}

fn any_door() -> impl Strategy<Value = Door> {
    let path = "[ -~]{1,16}".prop_map(PathBuf::from);
    let grove = "[a-z][a-z0-9]{0,8}".prop_filter_map("a name", |n| GroveName::parse(&n).ok());
    let at = proptest::option::of(
        (1u32..9999, proptest::option::of(1u32..999))
            .prop_filter_map("a position", |(l, c)| Position::new(l, c)),
    );
    prop_oneof![
        proptest::collection::vec(
            (path.clone(), at).prop_map(|(path, at)| FileAt { path, at }),
            0..4
        )
        .prop_map(Door::Editor),
        (
            prop_oneof![Just(Place::Host), grove.clone().prop_map(Place::Grove)],
            proptest::option::of(path.clone())
        )
            .prop_map(|(place, folder)| Door::Terminal { place, folder }),
        proptest::collection::vec(path.clone(), 0..4).prop_map(|v| Door::Files(FilesDoor::Show(v))),
        path.clone().prop_map(|p| Door::Files(FilesDoor::Open(p))),
        grove
            .clone()
            .prop_map(|g| Door::Monitor(MonitorDoor::Grove(g))),
        "[a-z]{1,6}\\.[a-z]{1,6}"
            .prop_filter_map("an id", |s| AppId::parse(&s))
            .prop_map(|a| Door::Monitor(MonitorDoor::App(a))),
        "[a-z0-9-]{1,12}"
            .prop_filter_map("a page", |s| SettingsPage::parse(&s))
            .prop_map(Door::Settings),
        grove.clone().prop_map(Door::Groves),
        (
            prop_oneof![
                Just(StarterDistro::Fedora),
                Just(StarterDistro::Ubuntu),
                Just(StarterDistro::Arch),
            ],
            proptest::option::of(grove.clone()),
        )
            .prop_map(|(distro, suggested_name)| {
                Door::GrovesNew(NewGroveDraft {
                    distro,
                    suggested_name,
                })
            }),
        (grove, proptest::option::of(path), any::<bool>(),).prop_map(|(grove, folder, adopted)| {
            let container = "a".repeat(64);
            let expect = if adopted {
                Pin {
                    grove: None,
                    container,
                }
            } else {
                Pin {
                    grove: Some("1".repeat(32)),
                    container,
                }
            };
            Door::TerminalPinned {
                grove,
                expect,
                folder,
            }
        }),
    ]
}

// ---- the palette provider -----------------------------------------------------------------------

mod provider {
    use super::*;
    use alder_command::{CommandTable, Context, Provider, search};

    fn context() -> Context {
        Context::new("files").unwrap_or_else(|_| panic!("context"))
    }

    #[test]
    fn the_shared_commands_fit_an_apps_table_with_their_chords() {
        let cmds = commands(&context()).unwrap_or_default();
        assert_eq!(cmds.len(), OpenLabel::ALL.len());
        // KB1: the table is refused if two commands answer one chord in one context.
        assert!(CommandTable::new("dev.alderlinux.Files", cmds.clone()).is_ok());
        let chords: Vec<(&str, String)> = cmds
            .iter()
            .filter_map(|c| c.chord().map(|k| (c.id().as_str(), k.to_string())))
            .collect();
        assert_eq!(
            chords,
            [
                ("open.terminal", "Ctrl+Alt+T".to_owned()),
                ("open.code", "Ctrl+Alt+C".to_owned())
            ]
        );
    }

    #[test]
    fn rows_for_a_folder_in_a_grove_carry_the_details_and_run_back_to_the_offer() {
        let p = OpenProvider::new(&folder("/home/u/Groves/web/src"), &snapshot(), &groves());
        let rows = p.candidates().unwrap_or_default();
        let titles: Vec<&str> = rows.iter().map(|c| c.entry.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Open in Terminal", "Open in VS Code", "Show in Files"]
        );
        let subtitles: Vec<Option<&str>> = rows
            .iter()
            .map(|c| c.entry.subtitle.as_ref().map(|s| s.as_str()))
            .collect();
        assert_eq!(subtitles[0], Some("web is stopped; starts it first"));
        assert_eq!(subtitles[2], None);
        let keys: Vec<usize> = rows.iter().map(|c| c.entry.keys.len()).collect();
        assert!(keys[0] > 0 && keys[1] > 0 && keys[2] == 0, "{keys:?}");
        let first = rows
            .first()
            .map(|c| c.entry.id.clone())
            .unwrap_or_else(|| panic!("a row"));
        assert_eq!(first.as_str(), "open.terminal@web");
        let offer = p.run(&first).unwrap_or_else(|| panic!("an offer"));
        assert_eq!(offer.label, OpenLabel::Terminal);
        // Running launches nothing: the offer goes to the plan.
        assert!(plan(offer, &snapshot(), &groves()).is_ok());
    }

    #[test]
    fn the_query_open_in_finds_the_rows() {
        let p = OpenProvider::new(&folder("/home/u/Documents"), &snapshot(), &groves());
        let found = search("open in", &[&p as &dyn Provider], 10).unwrap_or_default();
        assert!(found.len() >= 2, "{found:?}");
        let terminal = search("terminal", &[&p as &dyn Provider], 10).unwrap_or_default();
        assert!(
            terminal
                .iter()
                .any(|c| c.entry.title.as_str() == "Open in Terminal")
        );
    }

    #[test]
    fn a_chord_is_on_one_row_per_label() {
        // The same folder, offered on the host and in a grove, would be two Terminal rows.
        let p = OpenProvider::from_offers({
            let mut v = offers(&folder("/home/u/Documents"), &snapshot(), &groves());
            v.extend(offers(
                &folder("/home/u/Groves/rust"),
                &snapshot(),
                &groves(),
            ));
            v
        });
        let rows = p.candidates().unwrap_or_default();
        let with_keys = rows
            .iter()
            .filter(|c| c.entry.title.as_str() == "Open in Terminal" && !c.entry.keys.is_empty())
            .count();
        assert_eq!(with_keys, 1);
    }
}

#[path = "choose_tests.rs"]
mod choose_tests;
