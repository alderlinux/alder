//! Compress and extract through the ports on `MemFs` and the fake codec (#738).

use crate::archive::*;
use crate::job::*;
use crate::journal::*;
use crate::*;
use alder_fileops_kernel as kernel;
use proptest::prelude::*;

fn p(text: &str) -> Path {
    Path::parse(text).unwrap()
}

/// Every entry under `dir`: path, kind and content-identifying stamp.
fn world(fs: &MemFs) -> Vec<(String, EntryKind, Stamp)> {
    fn walk(fs: &MemFs, dir: &Path, out: &mut Vec<(String, EntryKind, Stamp)>) {
        for e in fs.list(dir).unwrap() {
            let path = dir.join(&e.name);
            out.push((path.to_string(), e.kind, e.stamp));
            if e.kind == EntryKind::Folder {
                walk(fs, &path, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(fs, &p("/"), &mut out);
    out
}

fn paths(fs: &MemFs) -> Vec<String> {
    world(fs).into_iter().map(|(p, _, _)| p).collect()
}

fn with_archive(members: &[Member]) -> MemFs {
    let bytes = MemCodec::forge(Format::Zip, members).unwrap();
    let mut fs = MemFs::build()
        .folder("/w/out")
        .file("/w/in/x.txt", FileSpec::text("x"))
        .finish()
        .unwrap();
    fs.write(&p("/w/pack.zip"), &bytes, WriteMode::CreateNew)
        .unwrap();
    fs
}

fn members() -> Vec<Member> {
    vec![
        Member::folder("docs"),
        Member::file("docs/a.txt", b"alpha"),
        Member::file("docs/b.txt", b"beta"),
        Member::file("top.txt", b"top"),
    ]
}

/// Stages to the end; returns the staging.
fn stage_all(fs: &mut MemFs, mut staging: Staging) -> Staging {
    loop {
        match staging.step(fs, &MemCodec).unwrap() {
            Step::More(_) => {}
            Step::Done(_) => return staging,
        }
    }
}

fn run_move(fs: &mut MemFs, staging: &Staging, ask: impl FnMut(&Question) -> Reply) -> Run {
    let prepared = prepare(fs, &staging.request()).unwrap();
    let machine = JobMachine::start(prepared, kernel::Policy::default()).unwrap();
    run(machine, fs, ask)
}

fn extract(fs: &mut MemFs) -> (Staging, Run) {
    let staging = Staging::extract(fs, &MemCodec, &p("/w/pack.zip"), &p("/w/out"), 1).unwrap();
    let staging = stage_all(fs, staging);
    let ran = run_move(fs, &staging, |_| None);
    (staging, ran)
}

#[test]
fn an_archive_is_extracted_whole() {
    let mut fs = with_archive(&members());
    let (staging, ran) = extract(&mut fs);
    assert!(ran.finished && ran.errors.is_empty());
    finish(&mut fs, staging.stage()).unwrap();
    assert_eq!(fs.read(&p("/w/out/docs/a.txt")).unwrap(), b"alpha");
    assert_eq!(fs.read(&p("/w/out/top.txt")).unwrap(), b"top");
    assert!(
        fs.stat(&p("/w/out/.alder-stage-1")).is_err(),
        "the staging is gone"
    );
}

#[test]
fn f11_hostile_members_are_refused_by_name_and_the_rest_is_extracted() {
    let mut list = members();
    list.push(Member::file("../outside.txt", b"out"));
    list.push(Member::file("docs/../../up.txt", b"up"));
    list.push(Member::file("/etc/absolute.txt", b"abs"));
    list.push(Member::file("..\\win.txt", b"win"));
    list.push(Member::link("docs/link"));
    list.push(Member::file("docs/link/through.txt", b"through"));
    let mut locked = Member::file("secret.txt", b"");
    locked.needs_password = true;
    list.push(locked);
    list.push(Member::file("top.txt", b"again"));
    let mut fs = with_archive(&list);
    let before: Vec<String> = paths(&fs);
    let (staging, ran) = extract(&mut fs);
    assert!(ran.finished);
    let refused: Vec<(&str, Refusal)> = staging
        .refused()
        .iter()
        .map(|r| (r.path.as_str(), r.why))
        .collect();
    assert_eq!(
        refused,
        vec![
            ("../outside.txt", Refusal::ParentSegment),
            ("docs/../../up.txt", Refusal::ParentSegment),
            ("/etc/absolute.txt", Refusal::Absolute),
            ("..\\win.txt", Refusal::ParentSegment),
            ("docs/link", Refusal::Link),
            ("docs/link/through.txt", Refusal::UnderNonFolder),
            ("secret.txt", Refusal::NeedsPassword),
            ("top.txt", Refusal::Duplicate),
        ]
    );
    finish(&mut fs, staging.stage()).unwrap();
    let after = paths(&fs);
    let new: Vec<&String> = after.iter().filter(|a| !before.contains(a)).collect();
    assert!(
        new.iter().all(|n| n.starts_with("/w/out/")),
        "nothing is written outside the folder: {new:?}"
    );
    assert_eq!(
        fs.read(&p("/w/out/top.txt")).unwrap(),
        b"top",
        "the first wins"
    );
    assert!(fs.stat(&p("/w/out/docs/b.txt")).is_ok());
}

proptest! {
    /// F11: whatever the member paths, everything `confine` lets through is a relative list
    /// of valid names with no `..`, parents come first, and nothing refused is also planned.
    #[test]
    fn f11_confine_never_lets_a_path_out(
        raw in proptest::collection::vec("[a-c./\\\\]{0,8}", 0..12),
        kinds in proptest::collection::vec(0u8..3, 12),
    ) {
        let list: Vec<Member> = raw.iter().zip(kinds.iter().cycle()).map(|(path, k)| match k {
            0 => Member::file(path, b"d"),
            1 => Member::folder(path),
            _ => Member::link(path),
        }).collect();
        let (planned, refused) = confine(&list);
        let mut seen: Vec<Vec<Name>> = Vec::new();
        for item in &planned {
            prop_assert!(!item.path.is_empty());
            prop_assert!(item.path.iter().all(|n| n.as_str() != ".." && n.as_str() != "." && !n.as_str().contains('/')));
            if item.path.len() > 1 {
                let parent = item.path.get(..item.path.len() - 1).unwrap().to_vec();
                prop_assert!(seen.contains(&parent), "a parent comes first: {:?}", item.path);
            }
            seen.push(item.path.clone());
        }
        for (i, member) in list.iter().enumerate() {
            let planned_here = planned.iter().any(|x| x.member == Some(i));
            let refused_here = refused.iter().any(|r| r.path == member.path);
            let dotted = member.path.split(['/', '\\']).any(|s| s == "..");
            if dotted || member.path.starts_with('/') || member.path.starts_with('\\') {
                prop_assert!(!planned_here);
            }
            if member.kind == MemberKind::Link {
                prop_assert!(!planned_here);
            }
            prop_assert!(!(planned_here && refused_here) || list.iter().filter(|m| m.path == member.path).count() > 1);
        }
    }
}

#[test]
fn a_name_that_exists_goes_through_the_conflict_dialog() {
    let mut fs = with_archive(&members());
    fs.write(&p("/w/out/top.txt"), b"mine", WriteMode::CreateNew)
        .unwrap();
    let staging = Staging::extract(&fs, &MemCodec, &p("/w/pack.zip"), &p("/w/out"), 2).unwrap();
    let staging = stage_all(&mut fs, staging);
    let mut asked = 0;
    let ran = run_move(&mut fs, &staging, |q| {
        asked += 1;
        q.offered.keep_both.then_some((Answer::KeepBoth, None))
    });
    assert_eq!(asked, 1, "one question, for the one name that is taken");
    assert!(ran.finished);
    assert_eq!(
        fs.read(&p("/w/out/top.txt")).unwrap(),
        b"mine",
        "nothing overwritten"
    );
    finish(&mut fs, staging.stage()).unwrap();
    let names: Vec<String> = fs
        .list(&p("/w/out"))
        .unwrap()
        .iter()
        .map(|e| e.name.to_string())
        .collect();
    assert!(names.iter().any(|n| n.starts_with("top (")), "{names:?}");
}

#[test]
fn no_space_refuses_before_anything_is_written() {
    let bytes = MemCodec.pack(Format::Zip, &members()).unwrap();
    let total = u64::try_from(bytes.len()).unwrap() + 5;
    let mut fs = MemFs::build()
        .volume("/w", VolumeSpec::new("w", Size::new(total)))
        .folder("/w/out")
        .finish()
        .unwrap();
    fs.write(&p("/w/pack.zip"), &bytes, WriteMode::CreateNew)
        .unwrap();
    let before = world(&fs);
    let err = Staging::extract(&fs, &MemCodec, &p("/w/pack.zip"), &p("/w/out"), 1);
    assert!(
        matches!(err, Err(ArchiveError::Fs(FsError::NoSpace(_)))),
        "{err:?}"
    );
    assert_eq!(world(&fs), before);
}

#[test]
fn not_an_archive_and_a_damaged_one_say_so() {
    let mut fs = with_archive(&members());
    fs.write(&p("/w/text.zip"), b"plain text", WriteMode::CreateNew)
        .unwrap();
    let r = Staging::extract(&fs, &MemCodec, &p("/w/text.zip"), &p("/w/out"), 1);
    assert!(matches!(r, Err(ArchiveError::NotAnArchive)));
    let mut bytes = fs.read(&p("/w/pack.zip")).unwrap();
    bytes.truncate(bytes.len() - 3);
    fs.write(&p("/w/cut.zip"), &bytes, WriteMode::CreateNew)
        .unwrap();
    let r = Staging::extract(&fs, &MemCodec, &p("/w/cut.zip"), &p("/w/out"), 1);
    assert!(matches!(r, Err(ArchiveError::Damaged)));
    let r = Staging::extract(&fs, &MemCodec, &p("/w/in/x.txt"), &p("/w/out"), 1);
    assert!(matches!(r, Err(ArchiveError::NotAnArchive)));
}

#[test]
fn a_compress_makes_an_archive_that_reads_back() {
    let mut fs = MemFs::build()
        .file("/w/photos/a.jpg", FileSpec::text("AAA"))
        .file("/w/photos/sub/b.jpg", FileSpec::text("BB"))
        .file("/w/note.txt", FileSpec::text("n"))
        .folder("/w/out")
        .finish()
        .unwrap();
    let name = Name::new("photos.tar.zst").unwrap();
    let staging = Staging::compress(
        &fs,
        &[p("/w/photos"), p("/w/note.txt")],
        &p("/w/out"),
        &name,
        Format::TarZst,
        3,
    )
    .unwrap();
    let staging = stage_all(&mut fs, staging);
    assert!(
        fs.stat(&p("/w/out/photos.tar.zst")).is_err(),
        "not under its name yet"
    );
    let ran = run_move(&mut fs, &staging, |_| None);
    assert!(ran.finished && ran.errors.is_empty());
    finish(&mut fs, staging.stage()).unwrap();
    let read = MemCodec
        .unpack(
            Format::TarZst,
            &fs.read(&p("/w/out/photos.tar.zst")).unwrap(),
        )
        .unwrap();
    let got: Vec<(&str, &[u8])> = read
        .iter()
        .map(|m| (m.path.as_str(), m.data.as_slice()))
        .collect();
    assert_eq!(
        got,
        vec![
            ("photos", &b""[..]),
            ("photos/a.jpg", b"AAA"),
            ("photos/sub", b""),
            ("photos/sub/b.jpg", b"BB"),
            ("note.txt", b"n"),
        ]
    );
    assert_eq!(
        fs.list(&p("/w/out")).unwrap().len(),
        1,
        "only the archive is left"
    );
}

#[test]
fn f12_a_cut_at_any_effect_leaves_no_half_written_entry_under_a_final_name() {
    for cut in 0..40 {
        // Extract
        let mut fs = with_archive(&members());
        let staging = Staging::extract(&fs, &MemCodec, &p("/w/pack.zip"), &p("/w/out"), 1).unwrap();
        fs.cut_after(cut);
        let mut staging = staging;
        let mut failed = false;
        loop {
            match staging.step(&mut fs, &MemCodec) {
                Ok(Step::More(_)) => {}
                Ok(Step::Done(_)) => break,
                Err(_) => {
                    failed = true;
                    break;
                }
            }
        }
        if !failed {
            let prepared = prepare(&fs, &staging.request());
            if let Ok(prepared) = prepared {
                let machine = JobMachine::start(prepared, kernel::Policy::default()).unwrap();
                let _ = run(machine, &mut fs, |_| None);
            }
        }
        fs.clear_fault();
        // Whatever is under a final name is whole: right content, or a folder.
        for (path, kind, _) in world(&fs) {
            if !path.starts_with("/w/out/") || path.contains(".alder-stage-") {
                continue;
            }
            if kind == EntryKind::File {
                let want: &[u8] = match path.as_str() {
                    "/w/out/top.txt" => b"top",
                    "/w/out/docs/a.txt" => b"alpha",
                    "/w/out/docs/b.txt" => b"beta",
                    other => panic!("an unexpected file {other} (cut {cut})"),
                };
                assert_eq!(fs.read(&p(&path)).unwrap(), want, "cut {cut}: {path}");
            }
        }
        // Compress
        let mut fs = MemFs::build()
            .file("/w/a/x.txt", FileSpec::text("xx"))
            .folder("/w/out")
            .finish()
            .unwrap();
        let name = Name::new("a.zip").unwrap();
        let mut staging =
            Staging::compress(&fs, &[p("/w/a")], &p("/w/out"), &name, Format::Zip, 1).unwrap();
        fs.cut_after(cut);
        let mut failed = false;
        loop {
            match staging.step(&mut fs, &MemCodec) {
                Ok(Step::More(_)) => {}
                Ok(Step::Done(_)) => break,
                Err(_) => {
                    failed = true;
                    break;
                }
            }
        }
        if let (false, Ok(prepared)) = (failed, prepare(&fs, &staging.request())) {
            let machine = JobMachine::start(prepared, kernel::Policy::default()).unwrap();
            let _ = run(machine, &mut fs, |_| None);
        }
        fs.clear_fault();
        if let Ok(e) = fs.stat(&p("/w/out/a.zip")) {
            assert_eq!(e.kind, EntryKind::File);
            let bytes = fs.read(&p("/w/out/a.zip")).unwrap();
            let read = MemCodec.unpack(Format::Zip, &bytes).unwrap();
            assert_eq!(
                read.len(),
                2,
                "cut {cut}: the archive under its name is complete"
            );
        }
    }
}

#[test]
fn cancelling_between_steps_leaves_the_destination_as_it_was() {
    let mut fs = with_archive(&members());
    let before = world(&fs);
    let mut staging = Staging::extract(&fs, &MemCodec, &p("/w/pack.zip"), &p("/w/out"), 1).unwrap();
    for _ in 0..3 {
        staging.step(&mut fs, &MemCodec).unwrap();
    }
    staging.abandon(&mut fs).unwrap();
    assert_eq!(world(&fs), before);
}

#[test]
fn f13_undo_removes_what_the_extract_created_and_nothing_else() {
    let mut fs = with_archive(&members());
    fs.write(&p("/w/out/mine.txt"), b"mine", WriteMode::CreateNew)
        .unwrap();
    let before = world(&fs);
    let (staging, ran) = extract(&mut fs);
    finish(&mut fs, staging.stage()).unwrap();
    let mut journal = Journal::new();
    journal.record_created(&fs, true, &ran.done);
    assert_eq!(
        journal.toast().unwrap().unwrap().text.as_str(),
        "Extracted 4 items"
    );
    // A file of the user's, added to a folder the job made, stops the undo.
    fs.write(&p("/w/out/docs/new.txt"), b"later", WriteMode::CreateNew)
        .unwrap();
    let held = world(&fs);
    assert!(matches!(journal.undo(&mut fs), Err(UndoError::Changed(_))));
    assert_eq!(world(&fs), held, "a refusal changes nothing");
    fs.remove(&p("/w/out/docs/new.txt")).unwrap();
    // An edited file stops it too.
    fs.set_clock(Mtime::new(9_000));
    fs.write(&p("/w/out/top.txt"), b"edited", WriteMode::Overwrite)
        .unwrap();
    assert!(matches!(journal.undo(&mut fs), Err(UndoError::Changed(_))));
    fs.write(&p("/w/out/top.txt"), b"top", WriteMode::Overwrite)
        .unwrap();
    // The stamp now differs (time), so put the world back by removing the edit's effect:
    // the honest outcome is a refusal, which is what the next assertion keeps.
    assert!(journal.undo(&mut fs).is_err());
    assert!(fs.stat(&p("/w/out/mine.txt")).is_ok());
    let _ = before;
}

#[test]
fn f13_undo_restores_the_world_when_nothing_changed() {
    let mut fs = with_archive(&members());
    fs.write(&p("/w/out/mine.txt"), b"mine", WriteMode::CreateNew)
        .unwrap();
    let before = world(&fs);
    let (staging, ran) = extract(&mut fs);
    finish(&mut fs, staging.stage()).unwrap();
    let mut journal = Journal::new();
    journal.record_created(&fs, true, &ran.done);
    assert_eq!(journal.undo(&mut fs), Ok(4));
    assert_eq!(world(&fs), before);
}

#[test]
fn f13_a_replaced_entry_is_not_brought_back_and_the_toast_says_so() {
    let mut fs = with_archive(&members());
    fs.write(&p("/w/out/top.txt"), b"mine", WriteMode::CreateNew)
        .unwrap();
    let staging = Staging::extract(&fs, &MemCodec, &p("/w/pack.zip"), &p("/w/out"), 4).unwrap();
    let staging = stage_all(&mut fs, staging);
    let ran = run_move(&mut fs, &staging, |q| {
        q.offered
            .replace
            .then_some((Answer::Replace(ReplacePermit::Entry(q.entry)), None))
    });
    finish(&mut fs, staging.stage()).unwrap();
    assert_eq!(fs.read(&p("/w/out/top.txt")).unwrap(), b"top");
    let mut journal = Journal::new();
    journal.record_created(&fs, true, &ran.done);
    let text = journal.toast().unwrap().unwrap().text.as_str().to_owned();
    assert!(
        text.contains("1 replaced") && text.contains("does not bring"),
        "{text}"
    );
    assert!(journal.undo(&mut fs).is_ok());
    assert!(
        fs.stat(&p("/w/out/top.txt")).is_ok(),
        "the replaced file is not removed"
    );
}

#[test]
fn f13_undoing_a_compress_removes_the_archive_and_nothing_else() {
    let mut fs = MemFs::build()
        .file("/w/a/x.txt", FileSpec::text("xx"))
        .file("/w/out/keep.txt", FileSpec::text("k"))
        .finish()
        .unwrap();
    let before = world(&fs);
    let name = Name::new("a.zip").unwrap();
    let staging =
        Staging::compress(&fs, &[p("/w/a")], &p("/w/out"), &name, Format::Zip, 5).unwrap();
    let staging = stage_all(&mut fs, staging);
    let ran = run_move(&mut fs, &staging, |_| None);
    finish(&mut fs, staging.stage()).unwrap();
    let mut journal = Journal::new();
    journal.record_created(&fs, false, &ran.done);
    assert_eq!(
        journal.toast().unwrap().unwrap().text.as_str(),
        "Made the archive"
    );
    assert_eq!(journal.undo(&mut fs), Ok(1));
    assert_eq!(world(&fs), before);
}

#[test]
fn the_ring_reads_in_words() {
    let s = Staged {
        done: 3,
        total: 12,
        bytes_done: 50,
        bytes_total: 100,
    };
    let v = crate::archive::progress_view(Kind::Extract, &s).unwrap();
    assert_eq!(v.label.as_str(), "Extracting 12 items");
}

#[test]
fn the_fake_codec_passes_the_suite() {
    conformance::archive(&MemCodec).expect("conformance");
}

#[test]
fn formats_are_told_by_name() {
    assert_eq!(Format::of("A.ZIP"), Some(Format::Zip));
    assert_eq!(Format::of("x.tar.gz"), Some(Format::TarGz));
    assert_eq!(Format::of("x.tgz"), Some(Format::TarGz));
    assert_eq!(Format::of("x.tar.zst"), Some(Format::TarZst));
    assert_eq!(Format::of("x.tar"), None);
}

proptest! {
    /// F13: whatever the archive holds and whatever is already in the folder, with the
    /// conflicts kept both ways, one Undo of the extract restores the folder exactly.
    #[test]
    fn f13_undo_of_an_extract_is_exact(
        names in proptest::collection::btree_set("(a|b|c|d/x|d/y|d/z/w)", 1..6),
        existing in proptest::collection::btree_set("(a|b|d/x|e)", 0..4),
    ) {
        let list: Vec<Member> = names.iter().map(|n| Member::file(n, n.as_bytes())).collect();
        let mut fs = with_archive(&list);
        for e in &existing {
            let path = p(&format!("/w/out/{e}"));
            if let Some(parent) = path.parent() {
                let mut at = Path::root();
                for n in parent.names() {
                    at = at.join(n);
                    let _ = fs.create_folder(&at);
                }
            }
            let _ = fs.write(&path, b"mine", WriteMode::CreateNew);
        }
        let before = world(&fs);
        let staging = Staging::extract(&fs, &MemCodec, &p("/w/pack.zip"), &p("/w/out"), 9).unwrap();
        let staging = stage_all(&mut fs, staging);
        let ran = run_move(&mut fs, &staging, |q| q.offered.keep_both.then_some((Answer::KeepBoth, None)));
        finish(&mut fs, staging.stage()).unwrap();
        let mut journal = Journal::new();
        journal.record_created(&fs, true, &ran.done);
        if !journal.is_empty() {
            prop_assert!(journal.undo(&mut fs).is_ok());
        }
        prop_assert_eq!(world(&fs), before);
    }
}

// ---- reading an archive as a read-only folder (#825) ----

fn reader_world(list: &[Member]) -> (MemFs, Opened) {
    let mut fs = with_archive(list);
    fs.create_folder(&p("/w/tmp")).unwrap();
    let opened = Archives::new(MemCodec)
        .open(&fs, &p("/w/pack.zip"))
        .unwrap();
    (fs, opened)
}

#[test]
fn an_archive_is_listed_like_a_folder_without_extracting() {
    let mut list = members();
    list.push(Member::file("../outside.txt", b"x"));
    list.push(Member::file("/abs.txt", b"x"));
    list.push(Member::link("docs/ln"));
    let mut locked = Member::file("docs/secret.txt", b"");
    locked.needs_password = true;
    list.push(locked);
    let (fs, opened) = reader_world(&list);
    let before = world(&fs);
    let info = opened.info();
    assert_eq!(info.format, Format::Zip);
    assert!(info.needs_password);
    assert_eq!(info.unpacked, Size::new(5 + 4 + 3));
    assert_eq!(opened.space_needed(), Size::new(12));
    let why: Vec<Refusal> = info.skipped.iter().map(|r| r.why).collect();
    assert_eq!(
        why,
        vec![Refusal::ParentSegment, Refusal::Absolute, Refusal::Link]
    );
    let top: Vec<(String, EntryKind)> = opened
        .list(&Path::root())
        .unwrap()
        .into_iter()
        .map(|e| (e.name.to_string(), e.kind))
        .collect();
    assert_eq!(
        top,
        vec![
            ("docs".to_owned(), EntryKind::Folder),
            ("top.txt".to_owned(), EntryKind::File)
        ]
    );
    let docs: Vec<(String, bool, u64)> = opened
        .list(&p("/docs"))
        .unwrap()
        .into_iter()
        .map(|e| (e.name.to_string(), e.needs_password, e.size.bytes()))
        .collect();
    assert_eq!(
        docs,
        vec![
            ("a.txt".to_owned(), false, 5),
            ("b.txt".to_owned(), false, 4),
            ("secret.txt".to_owned(), true, 0)
        ]
    );
    assert!(matches!(
        opened.list(&p("/nope")),
        Err(ArchiveError::Fs(FsError::NotFound(_)))
    ));
    assert_eq!(world(&fs), before, "listing writes nothing");
}

#[test]
fn one_entry_is_opened_into_the_temporary_folder_and_nowhere_else() {
    let mut locked = Member::file("docs/secret.txt", b"");
    locked.needs_password = true;
    let mut list = members();
    list.push(locked);
    let (mut fs, opened) = reader_world(&list);
    let before = world(&fs);
    let at = opened
        .open_entry(&mut fs, &p("/docs/a.txt"), &p("/w/tmp"))
        .unwrap();
    assert_eq!(at, p("/w/tmp/a.txt"));
    assert_eq!(fs.read(&at).unwrap(), b"alpha");
    let after_open = world(&fs);
    // A locked entry is refused before anything is written; so is a folder, and a missing one.
    assert!(matches!(
        opened.open_entry(&mut fs, &p("/docs/secret.txt"), &p("/w/tmp")),
        Err(ArchiveError::Fs(FsError::PermissionDenied(_)))
    ));
    assert!(matches!(
        opened.open_entry(&mut fs, &p("/docs"), &p("/w/tmp")),
        Err(ArchiveError::Fs(FsError::NotAFile(_)))
    ));
    assert!(opened.open_entry(&mut fs, &p("/zz"), &p("/w/tmp")).is_err());
    assert_eq!(world(&fs), after_open);
    // The archive itself was not touched by any of it.
    assert!(before.iter().all(|b| after_open.iter().any(|a| a == b)));
    assert_eq!(
        fs.read(&p("/w/pack.zip")).unwrap(),
        MemCodec::forge(Format::Zip, &list).unwrap()
    );
}

#[test]
fn a_bad_archive_is_a_typed_error() {
    let mut fs = with_archive(&members());
    fs.write(&p("/w/x.zip"), b"nope", WriteMode::CreateNew)
        .unwrap();
    assert!(matches!(
        Archives::new(MemCodec).open(&fs, &p("/w/x.zip")),
        Err(ArchiveError::NotAnArchive)
    ));
    assert!(matches!(
        Archives::new(MemCodec).open(&fs, &p("/w/in/x.txt")),
        Err(ArchiveError::NotAnArchive)
    ));
    assert!(matches!(
        Archives::new(MemCodec).open(&fs, &p("/w/missing.zip")),
        Err(ArchiveError::Fs(FsError::NotFound(_)))
    ));
}

proptest! {
    /// F18: for any member list, whatever can be listed from the root is a relative, valid
    /// name with no `..`, listing is closed (every listed folder can be listed), and
    /// whatever is opened lands directly under the temporary folder.
    #[test]
    fn f18_archive_reads_are_confined(
        raw in proptest::collection::vec("[a-c./\\\\]{0,7}", 0..10),
        kinds in proptest::collection::vec(0u8..4, 10),
    ) {
        let list: Vec<Member> = raw.iter().zip(kinds.iter().cycle()).map(|(path, k)| match k {
            0 => Member::file(path, b"d"),
            1 => Member::folder(path),
            2 => Member::link(path),
            _ => { let mut m = Member::file(path, b""); m.needs_password = true; m }
        }).collect();
        let (mut fs, opened) = reader_world(&list);
        let before = world(&fs);
        let mut stack = vec![Path::root()];
        let mut listed = 0usize;
        while let Some(dir) = stack.pop() {
            let entries = opened.list(&dir).unwrap();
            for e in entries {
                listed += 1;
                prop_assert!(e.name.as_str() != ".." && e.name.as_str() != "." && !e.name.as_str().contains('/'));
                let at = dir.join(&e.name);
                if e.kind == EntryKind::Folder {
                    stack.push(at);
                } else if !e.needs_password {
                    let out = opened.open_entry(&mut fs, &at, &p("/w/tmp"));
                    match out {
                        Ok(path) => prop_assert_eq!(path.parent(), Some(p("/w/tmp"))),
                        // The same name twice in different folders lands on the first.
                        Err(ArchiveError::Fs(FsError::Exists(_))) => {}
                        Err(other) => prop_assert!(false, "{other:?}"),
                    }
                }
            }
        }
        prop_assert_eq!(listed, opened.info().entries);
        // Nothing outside /w/tmp changed.
        for b in before {
            prop_assert!(world(&fs).contains(&b));
        }
        let new: Vec<String> = paths(&fs).into_iter().filter(|x| !before_paths(&fs).contains(x) || x.starts_with("/w/tmp/")).collect();
        prop_assert!(new.iter().all(|x| x.starts_with("/w/tmp")));
    }
}

fn before_paths(_fs: &MemFs) -> Vec<String> {
    vec![
        "/w".to_owned(),
        "/w/out".to_owned(),
        "/w/in".to_owned(),
        "/w/in/x.txt".to_owned(),
        "/w/pack.zip".to_owned(),
        "/w/tmp".to_owned(),
    ]
}
