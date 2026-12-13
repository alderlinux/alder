//! Tests through the ports only.

use crate::*;
use proptest::prelude::*;

fn p(text: &str) -> Path {
    Path::parse(text).unwrap()
}

fn names(fs: &impl Tree, dir: &str) -> Vec<String> {
    fs.list(&p(dir))
        .unwrap()
        .iter()
        .map(|e| e.name.to_string())
        .collect()
}

fn home() -> MemFs {
    MemFs::build()
        .folder("/home/me/Pictures")
        .file(
            "/home/me/b.txt",
            FileSpec::text("bee").modified(Mtime::new(50)),
        )
        .file(
            "/home/me/a.txt",
            FileSpec::text("ay").modified(Mtime::new(40)),
        )
        .file(
            "/home/me/big.iso",
            FileSpec::sized(Size::new(4_000_000_000)),
        )
        .finish()
        .unwrap()
}

#[test]
fn paths_parse_and_refuse() {
    assert_eq!(p("/").to_string(), "/");
    assert_eq!(p("/a/b/").to_string(), "/a/b");
    assert_eq!(Path::parse("a"), Err(PathError::NotAbsolute));
    assert_eq!(Path::parse(""), Err(PathError::Empty));
    assert_eq!(Path::parse("/a//b"), Err(PathError::EmptySegment));
    assert_eq!(Path::parse("/a/../b"), Err(PathError::DotSegment));
    assert_eq!(Name::new("a/b"), Err(PathError::HasSeparator));
    assert_eq!(Name::new("a\0"), Err(PathError::HasNul));
    assert_eq!(p("/a/b").parent(), Some(p("/a")));
    assert_eq!(p("/").parent(), None);
    assert!(p("/a/b").is_below(&p("/a")));
    assert!(!p("/a").is_below(&p("/a")));
    assert!(!p("/ab").starts_with(&p("/a")));
    assert_eq!(
        p("/a/b/c").rebase(&p("/a"), &p("/x/y")),
        Some(p("/x/y/b/c"))
    );
    assert_eq!(p("/z").rebase(&p("/a"), &p("/x")), None);
}

#[test]
fn list_is_ordered_and_carries_kind_size_and_time() {
    let fs = home();
    assert_eq!(
        names(&fs, "/home/me"),
        ["Pictures", "a.txt", "b.txt", "big.iso"]
    );
    let entries = fs.list(&p("/home/me")).unwrap();
    let a = entries.iter().find(|e| e.name.as_str() == "a.txt").unwrap();
    assert_eq!(a.kind, EntryKind::File);
    assert_eq!(a.size, Size::new(2));
    assert_eq!(a.mtime, Mtime::new(40));
    assert_eq!(a.stamp.size, a.size);
    assert_eq!(a.stamp.mtime, a.mtime);
    let big = fs.stat(&p("/home/me/big.iso")).unwrap();
    assert_eq!(big.size, Size::new(4_000_000_000));
    assert_eq!(
        fs.list(&p("/home/me/a.txt")),
        Err(FsError::NotAFolder(p("/home/me/a.txt")))
    );
    assert_eq!(fs.list(&p("/nope")), Err(FsError::NotFound(p("/nope"))));
    assert_eq!(fs.stat(&Path::root()), Err(FsError::IsRoot));
    assert_eq!(names(&fs, "/"), ["home"]);
}

#[test]
fn write_then_read_back() {
    let mut fs = home();
    let new = p("/home/me/c.txt");
    let st = fs.write(&new, b"sea", WriteMode::CreateNew).unwrap();
    assert_eq!(fs.read(&new).unwrap(), b"sea");
    assert_eq!(st.size, Size::new(3));
    assert!(st.hash.is_some());
    assert_eq!(
        fs.write(&new, b"x", WriteMode::CreateNew),
        Err(FsError::Exists(new.clone()))
    );
    let st2 = fs.write(&new, b"seas", WriteMode::Overwrite).unwrap();
    assert_eq!(st2.id, st.id, "overwriting keeps the entry's identity");
    assert!(st2.mtime > st.mtime);
    assert!(!st.matches(&st2));
    assert!(
        fs.stat(&new).unwrap().stamp.matches(&st2),
        "a listing has no hash and still matches"
    );
    assert_eq!(
        fs.write(&p("/home/ghost/x"), b"", WriteMode::CreateNew),
        Err(FsError::NotFound(p("/home/ghost")))
    );
    assert_eq!(
        fs.write(&p("/home/me/a.txt/x"), b"", WriteMode::CreateNew),
        Err(FsError::NotAFolder(p("/home/me/a.txt")))
    );
    assert_eq!(
        fs.write(&p("/home/me/Pictures"), b"", WriteMode::Overwrite),
        Err(FsError::NotAFile(p("/home/me/Pictures")))
    );
    assert_eq!(
        fs.read(&p("/home/me/Pictures")),
        Err(FsError::NotAFile(p("/home/me/Pictures")))
    );
}

#[test]
fn recreated_path_is_a_new_entry() {
    let mut fs = home();
    let a = p("/home/me/a.txt");
    let old = fs.stat(&a).unwrap().stamp;
    fs.remove(&a).unwrap();
    fs.write(&a, b"ay", WriteMode::CreateNew).unwrap();
    assert_ne!(fs.stat(&a).unwrap().stamp.id, old.id);
}

#[test]
fn rename_keeps_identity_and_takes_the_subtree() {
    let mut fs = MemFs::build()
        .file("/d/x/1.txt", FileSpec::text("1"))
        .file("/d/x/y/2.txt", FileSpec::text("2"))
        .folder("/e")
        .finish()
        .unwrap();
    let before = fs.stat(&p("/d/x")).unwrap().stamp;
    fs.rename(&p("/d/x"), &p("/e/z"), RenameMode::NoReplace)
        .unwrap();
    assert_eq!(fs.stat(&p("/e/z")).unwrap().stamp.id, before.id);
    assert_eq!(fs.read(&p("/e/z/y/2.txt")).unwrap(), b"2");
    assert_eq!(fs.stat(&p("/d/x")), Err(FsError::NotFound(p("/d/x"))));
    assert_eq!(
        fs.rename(&p("/e/z"), &p("/e/z/y/w"), RenameMode::NoReplace),
        Err(FsError::IntoItself(p("/e/z")))
    );
    assert_eq!(
        fs.rename(&p("/e"), &Path::root(), RenameMode::NoReplace),
        Err(FsError::IsRoot)
    );
    assert_eq!(
        fs.rename(&p("/e/z"), &p("/e/z"), RenameMode::NoReplace)
            .map(|s| s.id),
        Ok(before.id)
    );
}

#[test]
fn rename_onto_existing() {
    let mut fs = home();
    let (a, b) = (p("/home/me/a.txt"), p("/home/me/b.txt"));
    assert_eq!(
        fs.rename(&a, &b, RenameMode::NoReplace),
        Err(FsError::Exists(b.clone()))
    );
    let a_id = fs.stat(&a).unwrap().stamp.id;
    fs.rename(&a, &b, RenameMode::ReplaceFile).unwrap();
    assert_eq!(fs.read(&b).unwrap(), b"ay");
    assert_eq!(fs.stat(&b).unwrap().stamp.id, a_id);
    assert_eq!(fs.stat(&a), Err(FsError::NotFound(a)));
    let pics = p("/home/me/Pictures");
    assert_eq!(
        fs.rename(&b, &pics, RenameMode::ReplaceFile),
        Err(FsError::NotAFile(pics.clone()))
    );
    assert_eq!(
        fs.rename(&pics, &p("/home/me/big.iso"), RenameMode::ReplaceFile),
        Err(FsError::Exists(p("/home/me/big.iso")))
    );
}

#[test]
fn remove_refuses_a_full_folder() {
    let mut fs = home();
    assert_eq!(
        fs.remove(&p("/home/me")),
        Err(FsError::NotEmpty(p("/home/me")))
    );
    assert_eq!(fs.remove(&Path::root()), Err(FsError::IsRoot));
    fs.remove(&p("/home/me/Pictures")).unwrap();
    assert_eq!(names(&fs, "/home/me"), ["a.txt", "b.txt", "big.iso"]);
}

#[test]
fn create_folder_needs_a_parent() {
    let mut fs = home();
    fs.create_folder(&p("/home/me/New")).unwrap();
    assert_eq!(
        fs.create_folder(&p("/home/me/New")),
        Err(FsError::Exists(p("/home/me/New")))
    );
    assert_eq!(
        fs.create_folder(&p("/x/y")),
        Err(FsError::NotFound(p("/x")))
    );
}

#[test]
fn compare_files() {
    let fs = MemFs::build()
        .file("/a", FileSpec::text("same"))
        .file("/b", FileSpec::text("same"))
        .file("/c", FileSpec::text("diff"))
        .file("/s1", FileSpec::sized(Size::new(10)))
        .file("/s2", FileSpec::sized(Size::new(10)))
        .file("/s3", FileSpec::sized(Size::new(11)))
        .folder("/d")
        .finish()
        .unwrap();
    assert_eq!(fs.compare(&p("/a"), &p("/b")), Ok(Comparison::Identical));
    assert_eq!(fs.compare(&p("/a"), &p("/c")), Ok(Comparison::Different));
    assert_eq!(fs.compare(&p("/s1"), &p("/s2")), Ok(Comparison::Identical));
    assert_eq!(fs.compare(&p("/s1"), &p("/s3")), Ok(Comparison::Different));
    assert_eq!(
        fs.compare(&p("/a"), &p("/d")),
        Err(FsError::NotAFile(p("/d")))
    );
}

#[test]
fn trash_and_restore() {
    let mut fs = home();
    let a = p("/home/me/a.txt");
    let before = fs.stat(&a).unwrap();
    let item = fs.trash(&a).unwrap();
    assert_eq!(item.original, a);
    assert_eq!(item.size, Size::new(2));
    assert_eq!(fs.count().unwrap(), 1);
    assert_eq!(fs.stat(&a), Err(FsError::NotFound(a.clone())));
    // The name is taken in the meantime: the restore is refused and the item stays.
    fs.write(&a, b"new", WriteMode::CreateNew).unwrap();
    assert_eq!(fs.restore(item.id), Err(FsError::Exists(a.clone())));
    assert_eq!(fs.count().unwrap(), 1);
    fs.remove(&a).unwrap();
    assert_eq!(fs.restore(item.id), Ok(a.clone()));
    assert_eq!(fs.count().unwrap(), 0);
    assert_eq!(
        fs.stat(&a).unwrap(),
        before,
        "restored with its identity, size and time"
    );
    assert_eq!(fs.restore(item.id), Err(FsError::NotInTrash(item.id)));
}

#[test]
fn trash_takes_a_folder_whole_and_restore_needs_the_parent() {
    let mut fs = MemFs::build()
        .file("/w/p/1.txt", FileSpec::text("1"))
        .file("/w/p/q/2.txt", FileSpec::text("2"))
        .finish()
        .unwrap();
    let item = fs.trash(&p("/w/p")).unwrap();
    assert_eq!(item.kind, EntryKind::Folder);
    assert_eq!(names(&fs, "/w"), Vec::<String>::new());
    fs.remove(&p("/w")).unwrap();
    assert_eq!(fs.restore(item.id), Err(FsError::NotFound(p("/w"))));
    fs.create_folder(&p("/w")).unwrap();
    fs.restore(item.id).unwrap();
    assert_eq!(fs.read(&p("/w/p/q/2.txt")).unwrap(), b"2");
    assert_eq!(fs.trash(&Path::root()), Err(FsError::IsRoot));
    assert_eq!(fs.trash(&p("/ghost")), Err(FsError::NotFound(p("/ghost"))));
}

#[test]
fn trash_fixture_and_a_volume_without_trash() {
    let mut fs = MemFs::build()
        .folder("/home/me")
        .trashed("/home/me/old.txt", FileSpec::text("old"))
        .file("/net/share/f.txt", FileSpec::text("f"))
        .volume(
            "/net/share",
            VolumeSpec::new("share", Size::new(100)).without_trash(),
        )
        .finish()
        .unwrap();
    let items = fs.items().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].original, p("/home/me/old.txt"));
    assert_eq!(
        fs.trash(&p("/net/share/f.txt")),
        Err(FsError::NoTrash(p("/net/share/f.txt")))
    );
    fs.remove(&p("/net/share/f.txt")).unwrap();
    fs.restore(items[0].id).unwrap();
    assert_eq!(fs.read(&p("/home/me/old.txt")).unwrap(), b"old");
}

#[test]
fn volumes_report_space_and_eject() {
    let mut fs = MemFs::build()
        .volume("/", VolumeSpec::new("system", Size::new(1_000)))
        .file("/media/usb/a", FileSpec::sized(Size::new(300)))
        .volume(
            "/media/usb",
            VolumeSpec::new("usb", Size::new(500)).ejectable(),
        )
        .volume(
            "/media/busy",
            VolumeSpec::new("busy", Size::new(5)).ejectable().busy(),
        )
        .finish()
        .unwrap();
    let vols = fs.volumes().unwrap();
    assert_eq!(vols.len(), 3);
    let usb = vols
        .iter()
        .find(|v| v.label.as_str() == "usb")
        .unwrap()
        .clone();
    assert_eq!((usb.total, usb.free), (Size::new(500), Size::new(200)));
    assert_eq!(
        volume_of(&vols, &p("/media/usb/a")).map(|v| v.id),
        Some(usb.id)
    );
    assert_eq!(
        volume_of(&vols, &p("/home")).map(|v| v.label.to_string()),
        Some("system".into())
    );
    // No room on the stick: refused, and the file is as it was.
    assert_eq!(
        fs.write(&p("/media/usb/a"), &[0u8; 600], WriteMode::Overwrite),
        Err(FsError::NoSpace(p("/media/usb/a")))
    );
    assert_eq!(fs.stat(&p("/media/usb/a")).unwrap().size, Size::new(300));
    let busy = vols.iter().find(|v| v.label.as_str() == "busy").unwrap().id;
    assert_eq!(Volumes::eject(&mut fs, busy), Err(FsError::Busy(busy)));
    let system = vols
        .iter()
        .find(|v| v.label.as_str() == "system")
        .unwrap()
        .id;
    assert_eq!(
        Volumes::eject(&mut fs, system),
        Err(FsError::PermissionDenied(Path::root()))
    );
    assert_eq!(
        Volumes::eject(&mut fs, VolumeId::new(99)),
        Err(FsError::NoSuchVolume(VolumeId::new(99)))
    );
    Volumes::eject(&mut fs, usb.id).unwrap();
    assert_eq!(fs.volumes().unwrap().len(), 2);
    assert_eq!(
        fs.stat(&p("/media/usb/a")),
        Err(FsError::NotFound(p("/media/usb/a")))
    );
}

#[test]
fn builder_reports_its_first_mistake() {
    assert_eq!(
        MemFs::build()
            .file("/a", FileSpec::text(""))
            .file("/a/b", FileSpec::text(""))
            .finish()
            .err(),
        Some(BuildError::Conflict(p("/a")))
    );
    assert_eq!(
        MemFs::build().folder("nope").finish().err(),
        Some(BuildError::BadPath(PathError::NotAbsolute))
    );
}

/// The scripted effect sequence used for fault injection: six effects.
fn script(fs: &mut MemFs) -> Result<(), FsError> {
    fs.create_folder(&p("/work"))?;
    fs.write(&p("/work/f.tmp"), b"new", WriteMode::CreateNew)?;
    fs.sync(&p("/work/f.tmp"))?;
    fs.rename(
        &p("/work/f.tmp"),
        &p("/work/f.txt"),
        RenameMode::ReplaceFile,
    )?;
    let item = fs.trash(&p("/work/f.txt"))?;
    fs.restore(item.id)?;
    Ok(())
}

fn fixture() -> MemFs {
    MemFs::build()
        .file("/work/f.txt", FileSpec::text("old"))
        .folder("/x")
        .finish()
        .unwrap()
}

#[test]
fn cut_after_each_effect_leaves_a_named_state() {
    // /work already exists in the fixture, so create_folder is refused and is not an effect.
    let mut fs = fixture();
    assert_eq!(script(&mut fs), Err(FsError::Exists(p("/work"))));
    assert_eq!(fs.effects_applied(), 0);

    // The same script without that first step: five effects.
    let steps = 5;
    for cut in 0..=steps {
        let mut fs = fixture();
        fs.cut_after(cut);
        let run = (|| -> Result<(), FsError> {
            fs.write(&p("/work/f.tmp"), b"new", WriteMode::CreateNew)?;
            fs.sync(&p("/work/f.tmp"))?;
            fs.rename(
                &p("/work/f.tmp"),
                &p("/work/f.txt"),
                RenameMode::ReplaceFile,
            )?;
            let item = fs.trash(&p("/work/f.txt"))?;
            fs.restore(item.id)?;
            Ok(())
        })();
        assert_eq!(fs.effects_applied(), cut.min(steps));
        fs.clear_fault();
        let text = fs.read(&p("/work/f.txt"));
        let tmp = fs.stat(&p("/work/f.tmp")).is_ok();
        let trashed = fs.count().unwrap();
        match cut {
            // Nothing happened, or only the temporary file exists: the old text is intact.
            0 => assert_eq!((text, tmp, trashed), (Ok(b"old".to_vec()), false, 0)),
            1 | 2 => assert_eq!((text, tmp, trashed), (Ok(b"old".to_vec()), true, 0)),
            // Renamed: the new text, no temporary.
            3 => assert_eq!((text, tmp, trashed), (Ok(b"new".to_vec()), false, 0)),
            // Trashed but not restored: the file is in the Trash, not lost.
            4 => assert_eq!(
                (text, tmp, trashed),
                (Err(FsError::NotFound(p("/work/f.txt"))), false, 1)
            ),
            _ => assert_eq!((text, tmp, trashed), (Ok(b"new".to_vec()), false, 0)),
        }
        assert_eq!(run.is_ok(), cut >= steps);
        if cut < steps {
            assert_eq!(run, Err(FsError::Interrupted));
        }
    }
}

#[test]
fn a_single_injected_failure_fails_once() {
    let mut fs = fixture();
    fs.fail_after(1, FsError::Io);
    fs.write(&p("/work/a"), b"1", WriteMode::CreateNew).unwrap();
    assert_eq!(
        fs.write(&p("/work/b"), b"2", WriteMode::CreateNew),
        Err(FsError::Io)
    );
    assert_eq!(fs.stat(&p("/work/b")), Err(FsError::NotFound(p("/work/b"))));
    fs.write(&p("/work/b"), b"2", WriteMode::CreateNew).unwrap();
    assert_eq!(fs.effects_applied(), 2);
    // A refused call does not consume the failure.
    let mut fs = fixture();
    fs.fail_after(0, FsError::Io);
    assert_eq!(fs.remove(&p("/ghost")), Err(FsError::NotFound(p("/ghost"))));
    assert_eq!(fs.remove(&p("/x")), Err(FsError::Io));
    fs.remove(&p("/x")).unwrap();
}

proptest! {
    /// Whatever the cut point and the sequence of writes, the file holds one of the texts written
    /// (never a mixture) and the identity never changes.
    #[test]
    fn overwrites_cut_anywhere_leave_one_whole_text(
        texts in proptest::collection::vec(proptest::collection::vec(any::<u8>(), 0..8), 1..6),
        cut in 0u32..8,
    ) {
        let mut fs = MemFs::build().file("/f", FileSpec::bytes(b"orig".to_vec())).finish().unwrap();
        let id = fs.stat(&p("/f")).unwrap().stamp.id;
        fs.cut_after(cut);
        for t in &texts {
            let _ = fs.write(&p("/f"), t, WriteMode::Overwrite);
        }
        let got = fs.read(&p("/f")).unwrap();
        let mut allowed = vec![b"orig".to_vec()];
        allowed.extend(texts.iter().cloned());
        prop_assert!(allowed.contains(&got));
        prop_assert_eq!(fs.stat(&p("/f")).unwrap().stamp.id, id);
    }

    /// Trashing then restoring anything in a generated flat folder restores its entry exactly.
    #[test]
    fn trash_then_restore_is_identity(count in 1usize..6, pick in 0usize..6) {
        let mut b = MemFs::build();
        for i in 0..count {
            b = b.file(&format!("/d/f{i}"), FileSpec::text(&format!("t{i}")).modified(Mtime::new(i as u64)));
        }
        let mut fs = b.finish().unwrap();
        let target = p(&format!("/d/f{}", pick % count));
        let before = fs.list(&p("/d")).unwrap();
        let item = fs.trash(&target).unwrap();
        prop_assert_eq!(fs.list(&p("/d")).unwrap().len(), count - 1);
        fs.restore(item.id).unwrap();
        prop_assert_eq!(fs.list(&p("/d")).unwrap(), before);
    }
}
