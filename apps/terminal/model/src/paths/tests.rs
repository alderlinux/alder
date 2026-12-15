use super::*;
use alder_apps::{
    AppEntry,
    door::{Door, DoorApp, FileAt},
    open::{FakeLauncher, Launcher},
};
use groves_core::kernel::GroveName;
use proptest::prelude::*;

fn roots() -> Roots {
    Roots {
        home: "/home/u".into(),
        groves: "/home/u/Groves".into(),
    }
}
fn work() -> Place {
    Place::Grove(GroveName::parse("work").unwrap())
}
fn diagnostic(text: &str) -> Option<Reference> {
    recognise(
        text,
        Path::new("/home/u/Groves/work/alder"),
        &work(),
        &roots(),
    )
}

proptest! {
    #[test]
    fn tm7_path_is_total_and_confined(
        text in prop_oneof![any::<String>(), "[a-zA-Z0-9/.:_~-]{0,256}", "(\\.\\./|/|src/|work/){0,20}x.rs(:[0-9]{0,12}){0,3}"],
        cwd in prop_oneof![any::<String>(), Just("/home/u/Groves/work/alder".into())],
    ) {
        if let Some(found) = recognise(&text, Path::new(&cwd), &work(), &roots()) {
            prop_assert!(found.path.starts_with("/home/u/Groves/work"));
            prop_assert!(!found.path.starts_with("/home/u/Groves/work/Projects"));
            prop_assert!(!found.path.components().any(|c| c == Component::ParentDir));
            prop_assert_eq!(found.location.grove().unwrap().as_str(), "work");
            prop_assert_eq!(locate(&found.path, &roots()), found.location);
        }
    }

    #[test]
    fn tm7_relative_positions_round_trip(file in "[a-z]{1,32}", line in 1..=u32::MAX, col in 1..=u32::MAX) {
        let found = diagnostic(&format!("src/{file}.rs:{line}:{col}")).unwrap();
        prop_assert_eq!(found.path, PathBuf::from(format!("/home/u/Groves/work/alder/src/{file}.rs")));
        prop_assert_eq!(found.at, Position::new(line, Some(col)));
    }
}

#[test]
fn tm7_rejects_escapes_bad_positions_and_non_paths() {
    for text in [
        "/etc/passwd",
        "../../rust/src/file.rs",
        "/home/u/Groves/work2/x",
        "//host/a",
        "../../../x",
        "file:///home/u/Groves/work/a",
        "https://host/a:3",
        "foo.rs:0",
        "foo.rs:42:0",
        "foo.rs:4294967296",
        "a.rs:+2",
        "x.rs:1:",
        "x.rs:3:4:5",
        "-o",
        "a\0.rs",
        "a\u{202e}.rs",
        "$(x)/b",
        "word",
    ] {
        assert!(diagnostic(text).is_none(), "{text:?}");
    }
    assert!(diagnostic(&"a".repeat(65536)).is_none());
    assert!(recognise("a.rs", Path::new("."), &Place::Host, &roots()).is_none());
    assert!(recognise("a.rs", Path::new("/home/u"), &work(), &roots()).is_none());
    let parent = diagnostic("../x.rs:8").unwrap();
    let home = diagnostic("~/x.rs:8").unwrap();
    assert_eq!(parent.path, home.path);
    assert_eq!(parent.at, home.at);
    assert_eq!(parent.location, home.location);
    assert_eq!(
        parent.lookup_path(),
        Path::new("/home/u/Groves/work/alder/../x.rs")
    );
    assert_eq!(
        diagnostic("/home/u/Groves/work/x.rs:8").unwrap().at,
        Position::new(8, None)
    );
    let host = recognise(
        "./src/é.rs:42",
        Path::new("/home/u/a b"),
        &Place::Host,
        &roots(),
    )
    .unwrap();
    assert_eq!(host.path, Path::new("/home/u/a b/src/é.rs"));
}

#[test]
fn tm7_rejects_unverified_projects_and_canceled_components() {
    for token in [
        "~/Projects",
        "~/Projects/x.rs",
        "../Projects/x.rs",
        "/home/u/Groves/work/Projects/x.rs",
        "link/../x.rs",
        "sub/../../x.rs",
        "~/../work/x.rs",
    ] {
        assert!(diagnostic(token).is_none(), "{token}");
    }
    for cwd in [
        "/home/u/Groves/work/Projects/src",
        "/home/u/Groves/work/link/..",
    ] {
        assert!(recognise("x.rs", Path::new(cwd), &work(), &roots()).is_none());
    }
    assert!(diagnostic("~/Projects-old/x.rs").is_some());
    assert!(diagnostic("src/Projects/x.rs").is_some());
    assert!(
        recognise(
            "Projects/x.rs",
            Path::new("/home/u"),
            &Place::Host,
            &roots()
        )
        .is_some()
    );
}

#[test]
fn only_the_advertised_route_runs_and_only_editor_gets_positions() {
    let file = diagnostic("src/preview.rs:112:21").unwrap();
    let mut snap = Snapshot::default();
    let launcher = FakeLauncher::new();
    let mut editor = AppEntry::new(DoorApp::Editor.app_id(), "Editor");
    let text = MimeType::parse("text/plain").unwrap();
    editor.mime_types.push(text.clone());
    let mut other = alder_apps::parse_entry(
        "example.Viewer",
        "[Desktop Entry]\nType=Application\nName=Viewer\nExec=viewer",
    )
    .unwrap();
    let other_id = other.id.clone();
    other
        .mime_types
        .push(MimeType::parse("text/plain").unwrap());
    let folder = diagnostic("src/docs").unwrap();
    assert!(file.offer(EntryKind::File, &snap).is_none());
    snap.apps
        .push(AppEntry::new(DoorApp::Files.app_id(), "Files"));
    assert!(file.offer(EntryKind::Folder, &snap).is_none());
    let files = folder.offer(EntryKind::Folder, &snap).unwrap();
    assert_eq!(title(&files), "Show in Files");
    launcher
        .launch(&folder.confirm(&files, EntryKind::Folder, &snap).unwrap())
        .unwrap();
    snap.apps.push(other);
    let plain = file.offer(EntryKind::File, &snap).unwrap();
    assert!(snap.defaults.is_empty());
    assert_eq!(title(&plain), "Open");
    launcher
        .launch(&file.confirm(&plain, EntryKind::File, &snap).unwrap())
        .unwrap();
    snap.defaults.push((text, editor.id.clone()));
    snap.apps.push(editor);
    let shown = file.offer(EntryKind::File, &snap).unwrap();
    assert_eq!(title(&shown), "Open in Editor at line 112");
    assert!(file.confirm(&plain, EntryKind::File, &snap).is_none());
    assert!(folder.confirm(&shown, EntryKind::Folder, &snap).is_none());
    let changed = diagnostic("src/preview.rs:112:22").unwrap();
    assert!(changed.confirm(&shown, EntryKind::File, &snap).is_none());
    launcher
        .launch(&file.confirm(&shown, EntryKind::File, &snap).unwrap())
        .unwrap();
    snap.apps.pop();
    assert!(file.confirm(&shown, EntryKind::File, &snap).is_none());
    assert_eq!(
        launcher.launched(),
        [
            Launch::ShowItems(vec![folder.path]),
            Launch::OpenWith {
                app: other_id,
                paths: vec![file.path.clone()]
            },
            Launch::Door(Door::Editor(vec![FileAt {
                path: file.path,
                at: Position::new(112, Some(21))
            }]))
        ]
    );
}
