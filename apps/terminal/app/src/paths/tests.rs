use super::*;
use groves_core::kernel::GroveName;
use std::{cell::Cell, fs, os::unix::fs::symlink};

#[test]
fn directory_is_local_to_the_reporting_session() {
    let work = Place::Grove(GroveName::parse("work").unwrap());
    let uri = "file://work/home/u/Groves/work/a%20b";
    assert_eq!(
        directory(uri, &work),
        Some("/home/u/Groves/work/a b".into())
    );
    for bad in [
        "file://other.invalid/home/u",
        "https://work/",
        "file:///tmp?x",
        "file:///tmp#y",
        "file:///a%00b",
        "file:///bad%",
    ] {
        assert!(directory(bad, &work).is_none());
    }
}

#[test]
fn only_plain_entries_without_link_ancestors_are_eligible() {
    let kind = |path: &Path| Entry::open(path).map(|e| e.kind);
    let root = scratch("paths");
    let sub = root.join("sub");
    fs::create_dir(&sub).unwrap();
    fs::write(sub.join("x"), b"test").unwrap();
    symlink(&sub, root.join("link")).unwrap();
    assert_eq!(kind(&sub), Some(EntryKind::Folder));
    assert_eq!(kind(&sub.join("x")), Some(EntryKind::File));
    assert_eq!(kind(&sub.join("missing")), None);
    assert_eq!(kind(&root.join("link")), None);
    assert_eq!(kind(&root.join("link/x")), None);
    fs::remove_dir_all(root).unwrap();
}

fn scratch(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("alder-terminal-{label}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    dir
}

#[test]
fn grove_projects_shadow_never_offers_the_wrong_file() {
    let home = scratch("overlay");
    let roots = roots(home.clone());
    let work = Place::Grove(GroveName::parse("work").unwrap());
    let grove = roots.groves.join("work");
    let shared = home.join("Projects");
    let shadow = grove.join("Projects");
    fs::create_dir_all(&shadow).unwrap();
    fs::create_dir(&shared).unwrap();
    fs::write(shared.join("x.rs"), "shared").unwrap();
    fs::write(shadow.join("x.rs"), "shadow").unwrap();
    let host_file = |folder: &Path| {
        let path = paths::recognise("x.rs:7", folder, &Place::Host, &roots).unwrap();
        resolve(&path).unwrap()
    };
    assert!(!host_file(&shared).same(&host_file(&shadow)));
    assert!(paths::recognise("x.rs:7", &shadow, &work, &roots).is_none());
    assert!(paths::recognise("Projects/x.rs:7", &grove, &work, &roots).is_none());
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn parent_walks_cannot_hide_symlinks_missing_directories_or_files() {
    let home = scratch("parent");
    let roots = roots(home.clone());
    fs::write(home.join("x.rs"), "present").unwrap();
    fs::create_dir(home.join("dir")).unwrap();
    symlink(home.join("dir"), home.join("link")).unwrap();
    let parent = |leaf: &str| {
        let path = paths::recognise("../x.rs", &home.join(leaf), &Place::Host, &roots).unwrap();
        resolve(&path)
    };
    assert!(parent("dir").is_some());
    for name in ["link", "missing", "x.rs"] {
        let token = format!("{name}/../x.rs");
        assert!(paths::recognise(&token, &home, &Place::Host, &roots).is_none());
        assert!(parent(name).is_none());
    }
    fs::remove_dir_all(home).unwrap();
}

fn offered(reference: &Reference) -> Rc<Shown> {
    let entry = resolve(reference).unwrap();
    let apps = alder_terminal_model::fixtures::path_apps();
    let offer = reference.offer(entry.kind, &apps).unwrap();
    Rc::new(Shown { entry, offer })
}

#[test]
fn catalogue_replacement_and_queued_handoff_cannot_retarget_an_offer() {
    use alder_apps::open::FakeLauncher;
    let home = scratch("replace");
    let sub = home.join("sub");
    fs::create_dir(&sub).unwrap();
    let file = sub.join("x.rs");
    fs::write(&file, "original").unwrap();
    let reference =
        paths::recognise("sub/x.rs:12", &home, &Place::Host, &roots(home.clone())).unwrap();
    let shown = offered(&reference);
    let launcher = FakeLauncher::new();
    let (entry, apps) = live_inspection(&reference, || {
        Some(alder_terminal_model::fixtures::path_apps())
    })
    .unwrap();
    let queued = Handoff {
        launch: reference.confirm(&shown.offer, entry.kind, &apps).unwrap(),
        entry,
        reference: reference.clone(),
    };
    // Replace the file before the delayed catalogue reply. The new file
    // has the same path, kind and offer, but not the pinned identity.
    let changed = live_inspection(&reference, || {
        fs::remove_file(&file).unwrap();
        fs::write(&file, "replacement").unwrap();
        Some(apps)
    })
    .unwrap();
    assert!(!shown.entry.same(&changed.0));
    let context = glib::MainContext::new();
    context
        .with_thread_default(|| {
            let mut pointer = Pointer::default();
            let target = reference.clone();
            let sink = launcher.clone();
            let rechecked = Rc::new(Cell::new(false));
            let signal = rechecked.clone();
            pointer.confirm(
                shown,
                reference.clone(),
                std::future::ready(Some(changed)),
                move || {
                    signal.set(true);
                    Some(target)
                },
                Rc::new(move |handoff| assert!(handoff.deliver(&sink))),
            );
            while context.iteration(false) {}
            assert!(rechecked.get());
        })
        .unwrap();
    assert!(!queued.deliver(&launcher));
    assert!(launcher.launched().is_empty());
    // Even a symlink to the original directory must not pass the walk.
    assert!(
        live_inspection(&reference, || {
            let moved = home.join("moved");
            fs::rename(&sub, &moved).unwrap();
            symlink(moved, &sub).unwrap();
            Some(alder_terminal_model::fixtures::path_apps())
        })
        .is_none()
    );
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn leaving_after_release_preserves_confirmation_but_invalidating_the_pane_cancels_it() {
    use alder_apps::open::FakeLauncher;
    let home = scratch("release");
    fs::write(home.join("x.rs"), "content").unwrap();
    let reference = paths::recognise("x.rs:9", &home, &Place::Host, &roots(home.clone())).unwrap();
    let context = glib::MainContext::new();
    context
        .with_thread_default(|| {
            for invalidate in [false, true] {
                let launcher = FakeLauncher::new();
                let sink = launcher.clone();
                let target = reference.clone();
                let check = reference.clone();
                let mut pointer = Pointer::default();
                let resume = Rc::new(RefCell::new(None));
                let pending = resume.clone();
                pointer.confirm(
                    offered(&reference),
                    reference.clone(),
                    async move {
                        // Pause inspection until after pointer departure. No timing assumptions.
                        std::future::poll_fn(|cx| {
                            if pending.borrow().is_some() {
                                return std::task::Poll::Ready(());
                            }
                            *pending.borrow_mut() = Some(cx.waker().clone());
                            std::task::Poll::Pending
                        })
                        .await;
                        live_inspection(&target, || {
                            Some(alder_terminal_model::fixtures::path_apps())
                        })
                    },
                    move || Some(check),
                    Rc::new(move |handoff| assert!(handoff.deliver(&sink))),
                );
                while context.iteration(false) {}
                let waker = resume.borrow().clone().unwrap();
                pointer.leave();
                if invalidate {
                    pointer.invalidate();
                }
                waker.wake();
                while context.iteration(false) {}
                assert_eq!(launcher.launched().len(), usize::from(!invalidate));
            }
        })
        .unwrap();
    fs::remove_dir_all(home).unwrap();
}
