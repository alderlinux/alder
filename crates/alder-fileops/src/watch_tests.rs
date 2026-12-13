use crate::*;

fn p(text: &str) -> Path {
    Path::parse(text).unwrap()
}

fn fs() -> MemFs {
    MemFs::build()
        .file("/d/a.txt", FileSpec::text("a"))
        .folder("/d/sub")
        .file("/d/sub/deep.txt", FileSpec::text("deep"))
        .volume(
            "/media/usb",
            VolumeSpec::new("usb", Size::new(100)).ejectable(),
        )
        .file("/media/usb/f", FileSpec::text("f"))
        .finish()
        .unwrap()
}

#[test]
fn a_folder_watch_hears_its_children_through_every_port_effect() {
    let mut fs = fs();
    let sub = fs.watch(&p("/d")).unwrap();
    assert_eq!(sub.next(), None);

    let st = fs
        .write(&p("/d/b.txt"), b"b", WriteMode::CreateNew)
        .unwrap();
    assert_eq!(
        sub.next(),
        Some(Change::Appeared {
            path: p("/d/b.txt"),
            stamp: st
        })
    );

    let st = fs
        .write(&p("/d/b.txt"), b"bb", WriteMode::Overwrite)
        .unwrap();
    assert_eq!(
        sub.next(),
        Some(Change::Changed {
            path: p("/d/b.txt"),
            stamp: st
        })
    );

    fs.rename(&p("/d/b.txt"), &p("/d/c.txt"), RenameMode::NoReplace)
        .unwrap();
    assert_eq!(
        sub.next(),
        Some(Change::Renamed {
            from: p("/d/b.txt"),
            to: p("/d/c.txt")
        })
    );

    let item = fs.trash(&p("/d/c.txt")).unwrap();
    assert_eq!(
        sub.next(),
        Some(Change::Gone {
            path: p("/d/c.txt")
        })
    );

    fs.restore(item.id).unwrap();
    let restored = fs.stat(&p("/d/c.txt")).unwrap().stamp;
    assert_eq!(
        sub.next(),
        Some(Change::Appeared {
            path: p("/d/c.txt"),
            stamp: restored
        })
    );

    fs.remove(&p("/d/c.txt")).unwrap();
    assert_eq!(
        sub.next(),
        Some(Change::Gone {
            path: p("/d/c.txt")
        })
    );

    let made = fs.create_folder(&p("/d/new")).unwrap();
    assert_eq!(
        sub.next(),
        Some(Change::Appeared {
            path: p("/d/new"),
            stamp: made.stamp
        })
    );
    assert_eq!(sub.drain(), vec![]);
}

#[test]
fn a_folder_watch_does_not_hear_descendants_or_neighbours() {
    let mut fs = fs();
    let sub = fs.watch(&p("/d")).unwrap();
    fs.write(&p("/d/sub/deep.txt"), b"x", WriteMode::Overwrite)
        .unwrap();
    fs.write(&p("/media/usb/g"), b"x", WriteMode::CreateNew)
        .unwrap();
    assert_eq!(sub.drain(), vec![]);
}

#[test]
fn a_file_watch_hears_that_file_and_atomic_saves_arrive_as_a_rename() {
    let mut fs = fs();
    let file = fs.watch(&p("/d/a.txt")).unwrap();
    let folder = fs.watch(&p("/d")).unwrap();
    fs.write(&p("/d/other.txt"), b"x", WriteMode::CreateNew)
        .unwrap();
    assert_eq!(file.drain(), vec![]);
    folder.drain();

    fs.write(&p("/d/.a.tmp"), b"new", WriteMode::CreateNew)
        .unwrap();
    fs.rename(&p("/d/.a.tmp"), &p("/d/a.txt"), RenameMode::ReplaceFile)
        .unwrap();
    let renamed = Change::Renamed {
        from: p("/d/.a.tmp"),
        to: p("/d/a.txt"),
    };
    assert_eq!(file.drain(), vec![renamed.clone()]);
    assert!(folder.drain().contains(&renamed));
}

#[test]
fn another_program_writing_is_heard_and_is_not_an_effect() {
    let mut fs = fs();
    let sub = fs.watch(&p("/d/a.txt")).unwrap();
    fs.cut_after(0); // our own effects are cut, theirs are not
    let st = fs.outside_write(&p("/d/a.txt"), b"theirs").unwrap();
    assert_eq!(
        sub.next(),
        Some(Change::Changed {
            path: p("/d/a.txt"),
            stamp: st
        })
    );
    assert_eq!(fs.effects_applied(), 0);
    assert_eq!(
        fs.write(&p("/d/a.txt"), b"mine", WriteMode::Overwrite),
        Err(FsError::Interrupted)
    );
    assert_eq!(sub.next(), None, "a failed effect announces nothing");
    fs.outside_remove(&p("/d/a.txt")).unwrap();
    assert_eq!(
        sub.next(),
        Some(Change::Gone {
            path: p("/d/a.txt")
        })
    );
}

#[test]
fn a_dropped_subscription_receives_nothing() {
    let mut fs = fs();
    let sub = fs.watch(&p("/d")).unwrap();
    let keep = fs.watch(&p("/d")).unwrap();
    drop(sub);
    fs.write(&p("/d/x"), b"x", WriteMode::CreateNew).unwrap();
    assert_eq!(keep.drain().len(), 1);
    let (publisher, sub) = Subscription::channel();
    drop(sub);
    assert!(!publisher.send(Change::Gone { path: p("/d/x") }));
}

#[test]
fn events_for_one_entry_arrive_in_order() {
    let mut fs = fs();
    let sub = fs.watch(&p("/d")).unwrap();
    fs.write(&p("/d/e"), b"1", WriteMode::CreateNew).unwrap();
    fs.write(&p("/d/e"), b"2", WriteMode::Overwrite).unwrap();
    fs.remove(&p("/d/e")).unwrap();
    let kinds: Vec<&str> = sub
        .drain()
        .iter()
        .map(|c| match c {
            Change::Appeared { .. } => "appeared",
            Change::Changed { .. } => "changed",
            Change::Gone { .. } => "gone",
            Change::Renamed { .. } => "renamed",
            Change::PlaceGone { .. } => "place",
        })
        .collect();
    assert_eq!(kinds, ["appeared", "changed", "gone"]);
}

#[test]
fn ejecting_a_drive_says_the_place_went_away() {
    let mut fs = fs();
    let inside = fs.watch(&p("/media/usb")).unwrap();
    let file = fs.watch(&p("/media/usb/f")).unwrap();
    let elsewhere = fs.watch(&p("/d")).unwrap();
    let id = fs.volumes().unwrap()[0].id;
    Volumes::eject(&mut fs, id).unwrap();
    let gone = Change::PlaceGone {
        place: p("/media/usb"),
    };
    assert_eq!(inside.drain(), vec![gone.clone()]);
    assert_eq!(file.drain(), vec![gone]);
    assert_eq!(elsewhere.drain(), vec![]);
}

#[test]
fn watching_what_is_not_there_is_refused() {
    let mut fs = fs();
    assert_eq!(
        fs.watch(&p("/nope")).err(),
        Some(FsError::NotFound(p("/nope")))
    );
    assert!(fs.watch(&Path::root()).is_ok());
}
