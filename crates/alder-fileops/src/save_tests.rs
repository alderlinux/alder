//! F9 for the save protocol.

use crate::save::*;
use crate::*;
use proptest::prelude::*;

fn p(text: &str) -> Path {
    Path::parse(text).unwrap()
}

fn doc() -> Path {
    p("/docs/a.txt")
}

fn fs_with(text: &[u8]) -> MemFs {
    MemFs::build()
        .file("/docs/a.txt", FileSpec::bytes(text.to_vec()))
        .finish()
        .unwrap()
}

fn only_the_document(fs: &MemFs) -> bool {
    fs.list(&p("/docs"))
        .map(|l| l.len() == 1 && l.iter().all(|e| e.name.as_str() == "a.txt"))
        .unwrap_or(false)
}

#[test]
fn load_returns_bytes_and_the_stamp_to_save_with() {
    let fs = fs_with(b"old");
    let l = load(&fs, &doc()).unwrap();
    assert_eq!(l.bytes, b"old");
    assert_eq!(l.stamp.size, Size::new(3));
    assert_eq!(l.stamp.hash, Some(ContentHash::of(*b"old")));
    assert!(l.stamp.matches(&fs.stat(&doc()).unwrap().stamp));
    assert_eq!(
        load(&fs, &p("/docs/none")),
        Err(FsError::NotFound(p("/docs/none")))
    );
}

#[test]
fn save_replaces_and_returns_the_next_stamp() {
    let mut fs = fs_with(b"old");
    let opened = load(&fs, &doc()).unwrap();
    let s1 = save(&mut fs, &doc(), b"one", &opened.stamp, None).unwrap();
    assert_eq!(fs.read(&doc()).unwrap(), b"one");
    assert!(only_the_document(&fs), "no temporary file is left");
    // The stamp returned is the one the next save needs.
    let s2 = save(&mut fs, &doc(), b"two", &s1, None).unwrap();
    assert_eq!(fs.read(&doc()).unwrap(), b"two");
    assert!(s2.matches(&load(&fs, &doc()).unwrap().stamp));
    // The first stamp is stale now.
    assert!(matches!(
        save(&mut fs, &doc(), b"three", &opened.stamp, None),
        Err(SaveError::Changed { .. })
    ));
}

#[test]
fn save_new_never_overwrites() {
    let mut fs = fs_with(b"old");
    assert!(matches!(
        save_new(&mut fs, &doc(), b"new"),
        Err(SaveError::Failed {
            error: FsError::Exists(_),
            leftover: None
        })
    ));
    assert_eq!(fs.read(&doc()).unwrap(), b"old");
    assert!(only_the_document(&fs));
    save_new(&mut fs, &p("/docs/b.txt"), b"fresh").unwrap();
    assert_eq!(fs.read(&p("/docs/b.txt")).unwrap(), b"fresh");
}

#[test]
fn deleted_file_is_refused() {
    let mut fs = fs_with(b"old");
    let opened = load(&fs, &doc()).unwrap();
    fs.remove(&doc()).unwrap();
    assert_eq!(
        save(&mut fs, &doc(), b"new", &opened.stamp, None),
        Err(SaveError::Deleted)
    );
    assert_eq!(fs.list(&p("/docs")).unwrap().len(), 0);
}

#[test]
fn a_leftover_temporary_from_a_crash_does_not_block_saving() {
    let mut fs = MemFs::build()
        .file("/docs/a.txt", FileSpec::text("old"))
        .file("/docs/.a.txt.alder-save-0", FileSpec::text("junk"))
        .finish()
        .unwrap();
    let opened = load(&fs, &doc()).unwrap();
    save(&mut fs, &doc(), b"new", &opened.stamp, None).unwrap();
    assert_eq!(fs.read(&doc()).unwrap(), b"new");
}

#[test]
fn a_permit_fits_only_the_version_the_user_saw() {
    let mut fs = fs_with(b"old");
    let opened = load(&fs, &doc()).unwrap();
    fs.write(&doc(), b"theirs", WriteMode::Overwrite).unwrap();
    let Err(SaveError::Changed { disk }) = save(&mut fs, &doc(), b"mine", &opened.stamp, None)
    else {
        panic!("expected a refusal");
    };
    let permit = OverwritePermit::for_disk_version(disk);
    // The file changes again after the dialog: the permit is stale.
    fs.write(&doc(), b"theirs again", WriteMode::Overwrite)
        .unwrap();
    assert!(matches!(
        save(&mut fs, &doc(), b"mine", &opened.stamp, Some(&permit)),
        Err(SaveError::Changed { .. })
    ));
    assert_eq!(fs.read(&doc()).unwrap(), b"theirs again");
    // A permit for what is there now works.
    let Err(SaveError::Changed { disk }) = save(&mut fs, &doc(), b"mine", &opened.stamp, None)
    else {
        panic!("expected a refusal");
    };
    save(
        &mut fs,
        &doc(),
        b"mine",
        &opened.stamp,
        Some(&OverwritePermit::for_disk_version(disk)),
    )
    .unwrap();
    assert_eq!(fs.read(&doc()).unwrap(), b"mine");
}

#[test]
fn a_failed_save_cleans_up_and_a_cut_one_reports_the_leftover() {
    let mut fs = fs_with(b"old");
    let opened = load(&fs, &doc()).unwrap();
    fs.fail_after(1, FsError::NoSpace(doc())); // the sync
    assert!(matches!(
        save(&mut fs, &doc(), b"new", &opened.stamp, None),
        Err(SaveError::Failed {
            error: FsError::NoSpace(_),
            leftover: None
        })
    ));
    assert!(only_the_document(&fs));
    assert_eq!(fs.read(&doc()).unwrap(), b"old");

    let mut fs = fs_with(b"old");
    let opened = load(&fs, &doc()).unwrap();
    fs.cut_after(1);
    let Err(SaveError::Failed { error, leftover }) =
        save(&mut fs, &doc(), b"new", &opened.stamp, None)
    else {
        panic!("expected a failure");
    };
    assert_eq!(error, FsError::Interrupted);
    assert!(leftover.is_some());
}

/// The effects of a successful save: write the temporary file, sync it, rename it.
const SAVE_EFFECTS: u32 = 3;

#[test]
fn f9_cut_after_every_effect() {
    for cut in 0..=SAVE_EFFECTS.saturating_add(1) {
        let mut fs = fs_with(b"old");
        let opened = load(&fs, &doc()).unwrap();
        fs.cut_after(cut);
        let result = save(&mut fs, &doc(), b"new", &opened.stamp, None);
        fs.clear_fault();
        let text = fs.read(&doc()).unwrap();
        assert!(text == b"old" || text == b"new", "cut {cut}: {text:?}");
        if cut >= SAVE_EFFECTS {
            assert!(result.is_ok());
            assert_eq!(text, b"new");
        } else {
            assert!(matches!(
                result,
                Err(SaveError::Failed {
                    error: FsError::Interrupted,
                    ..
                })
            ));
            assert_eq!(text, b"old", "cut {cut}: the rename had not happened");
        }
    }
}

proptest! {
    /// Cut or failed at any effect with any texts: the file holds the old text or the new, whole;
    /// success means the new text; a plain failure leaves nothing behind.
    #[test]
    fn f9_save_is_atomic_and_never_stale(
        old in proptest::collection::vec(any::<u8>(), 0..16),
        new in proptest::collection::vec(any::<u8>(), 0..16),
        point in 0u32..5,
        cut in any::<bool>(),
    ) {
        let mut fs = fs_with(&old);
        let opened = load(&fs, &doc()).unwrap();
        if cut { fs.cut_after(point) } else { fs.fail_after(point, FsError::Io) }
        let result = save(&mut fs, &doc(), &new, &opened.stamp, None);
        fs.clear_fault();
        let text = fs.read(&doc()).unwrap();
        prop_assert!(text == old || text == new);
        match result {
            Ok(stamp) => {
                prop_assert_eq!(&text, &new);
                prop_assert!(stamp.matches(&fs.stat(&doc()).unwrap().stamp));
            }
            Err(SaveError::Failed { error, leftover }) => {
                if !cut {
                    prop_assert_eq!(error, FsError::Io);
                    prop_assert_eq!(leftover, None);
                    prop_assert!(only_the_document(&fs));
                }
                if text == new && new != old {
                    // Only possible if the rename landed before the cut was seen.
                    prop_assert!(false, "an Err result with the new text on disk");
                }
            }
            Err(other) => prop_assert!(false, "unexpected {other:?}"),
        }
    }

    /// Whatever changes the file after it was opened (a rewrite of any size, a rewrite of the same
    /// size, a delete and re-create, a delete), a save without a permit is refused and writes
    /// nothing.
    #[test]
    fn f9_stale_save_is_refused(
        old in proptest::collection::vec(any::<u8>(), 0..8),
        theirs in proptest::collection::vec(any::<u8>(), 0..8),
        mine in proptest::collection::vec(any::<u8>(), 0..8),
        how in 0u8..4,
    ) {
        let mut fs = fs_with(&old);
        let opened = load(&fs, &doc()).unwrap();
        match how {
            0 => { fs.write(&doc(), &theirs, WriteMode::Overwrite).unwrap(); }
            1 => { fs.write(&doc(), &old, WriteMode::Overwrite).unwrap(); }
            2 => {
                fs.remove(&doc()).unwrap();
                fs.write(&doc(), &old, WriteMode::CreateNew).unwrap();
            }
            _ => fs.remove(&doc()).unwrap(),
        }
        let before = fs.list(&p("/docs")).unwrap();
        let result = save(&mut fs, &doc(), &mine, &opened.stamp, None);
        let refused = matches!(result, Err(SaveError::Changed { .. }) | Err(SaveError::Deleted));
        prop_assert!(refused);
        prop_assert_eq!(fs.list(&p("/docs")).unwrap(), before, "a refusal changes nothing");
        // And the permit for what the dialog showed lets the save through.
        if let Err(SaveError::Changed { disk }) = result {
            save(&mut fs, &doc(), &mine, &opened.stamp, Some(&OverwritePermit::for_disk_version(disk))).unwrap();
            prop_assert_eq!(fs.read(&doc()).unwrap(), mine);
        }
    }
}

/// The modes #1162 names: private, a script, and the set-id bits.
const MODES: [u32; 5] = [0o600, 0o755, 0o4755, 0o2755, 0o640];

fn fs_with_mode(text: &[u8], mode: u32) -> MemFs {
    MemFs::build()
        .file("/docs/a.txt", FileSpec::bytes(text.to_vec()))
        .mode("/docs/a.txt", mode)
        .finish()
        .unwrap()
}

#[test]
fn a_save_keeps_the_mode_and_group_of_the_file() {
    for mode in MODES {
        let mut fs = MemFs::build()
            .file("/docs/a.txt", FileSpec::text("old"))
            .mode("/docs/a.txt", mode)
            .owned_by("/docs/a.txt", "me", "staff")
            .finish()
            .unwrap();
        let opened = load(&fs, &doc()).unwrap();
        save(&mut fs, &doc(), b"new", &opened.stamp, None).unwrap();
        assert_eq!(fs.mode_of(&doc()), Some(mode), "mode {mode:o}");
        assert_eq!(fs.details(&doc()).unwrap().group, "staff");
        assert!(only_the_document(&fs));
    }
}

#[test]
fn save_new_keeps_the_ports_default() {
    let mut fs = fs_with(b"x");
    save_new(&mut fs, &p("/docs/b.txt"), b"hello").unwrap();
    assert_eq!(fs.mode_of(&p("/docs/b.txt")), Some(0o644));
}

#[test]
fn create_like_refuses_what_it_cannot_copy_from_and_creates_nothing() {
    let mut fs = fs_with(b"x");
    let temp = p("/docs/t");
    assert_eq!(
        fs.create_like(&temp, b"y", &p("/docs/none")),
        Err(FsError::NotFound(p("/docs/none")))
    );
    assert_eq!(
        fs.create_like(&temp, b"y", &p("/docs")),
        Err(FsError::NotAFile(p("/docs")))
    );
    assert_eq!(
        fs.create_like(&doc(), b"y", &doc()),
        Err(FsError::Exists(doc()))
    );
    assert!(only_the_document(&fs));
}

#[test]
fn a_save_of_a_file_removed_since_it_was_opened_is_deleted() {
    let mut fs = fs_with(b"old");
    let opened = load(&fs, &doc()).unwrap();
    fs.outside_remove(&doc()).unwrap();
    assert_eq!(
        save(&mut fs, &doc(), b"new", &opened.stamp, None),
        Err(SaveError::Deleted)
    );
}

proptest! {
    /// At every state of a save (cut or failed after any effect), no `.alder-save-*` temporary
    /// file is wider than the file it replaces, and the file keeps its mode whichever text won.
    #[test]
    fn f9_the_temporary_file_is_never_wider(
        mode in prop::sample::select(MODES.to_vec()),
        point in 0u32..5,
        cut in any::<bool>(),
    ) {
        let mut fs = fs_with_mode(b"old", mode);
        let opened = load(&fs, &doc()).unwrap();
        if cut { fs.cut_after(point) } else { fs.fail_after(point, FsError::Io) }
        let _ = save(&mut fs, &doc(), b"new", &opened.stamp, None);
        fs.clear_fault();
        for entry in fs.list(&p("/docs")).unwrap() {
            let at = p("/docs").join(&entry.name);
            let seen = fs.mode_of(&at).unwrap();
            prop_assert_eq!(seen & !mode & 0o777, 0, "{} is wider than {:o}", entry.name, mode);
            prop_assert_eq!(seen, mode, "{} has another mode", entry.name);
        }
    }
}
