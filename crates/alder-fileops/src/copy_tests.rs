//! `Tree::copy` and the copy job on `MemFs` (#1163): the memory bound, the cut after every
//! effect, what a copy keeps, links, cancellation.

use crate::job::*;
use crate::*;
use alder_fileops_kernel as kernel;
use proptest::prelude::*;

fn p(text: &str) -> Path {
    Path::parse(text).unwrap()
}

fn keep_going(_: Size) -> bool {
    true
}

fn names(fs: &MemFs, dir: &str) -> Vec<String> {
    fs.list(&p(dir))
        .unwrap()
        .iter()
        .map(|e| e.name.to_string())
        .collect()
}

#[test]
fn a_copy_holds_one_chunk_however_large_the_file() {
    // 20 GiB of file, none of it held by the fixture: the copy streams it.
    let size = Size::new(20 * 1024 * 1024 * 1024);
    let mut fs = MemFs::build()
        .file("/in/big.iso", FileSpec::sized(size))
        .folder("/out")
        .finish()
        .unwrap();
    let mut last = 0;
    let mut calls = 0u64;
    fs.copy(&p("/in/big.iso"), &p("/out/big.iso"), false, &mut |b| {
        assert!(b.bytes() > last, "progress only grows");
        last = b.bytes();
        calls += 1;
        true
    })
    .unwrap();
    assert_eq!(last, size.bytes());
    assert_eq!(calls, size.bytes() / COPY_CHUNK, "one report per chunk");
    assert_eq!(fs.largest_copy_chunk(), COPY_CHUNK);
    assert_eq!(fs.stat(&p("/out/big.iso")).unwrap().size, size);
    assert_eq!(names(&fs, "/out"), ["big.iso"]);
}

fn replacing_world() -> MemFs {
    let mut old = vec![b'o'; 100];
    old.extend_from_slice(b"ld");
    let new = vec![b'n'; usize::try_from(COPY_CHUNK).unwrap() * 2 + 5];
    MemFs::build()
        .file("/in/f", FileSpec::bytes(new))
        .file("/out/f", FileSpec::bytes(old))
        .finish()
        .unwrap()
}

fn old_bytes() -> Vec<u8> {
    let mut old = vec![b'o'; 100];
    old.extend_from_slice(b"ld");
    old
}

#[test]
fn a_replacing_copy_cut_after_every_effect_leaves_the_old_file_or_the_new_whole() {
    let effects = {
        let mut fs = replacing_world();
        fs.copy(&p("/in/f"), &p("/out/f"), true, &mut keep_going)
            .unwrap();
        fs.effects_applied()
    };
    // create, three chunks, times, sync, rename.
    assert_eq!(effects, 7);
    for cut in 0..=effects {
        let mut fs = replacing_world();
        let new = fs.read(&p("/in/f")).unwrap();
        fs.cut_after(cut);
        let result = fs.copy(&p("/in/f"), &p("/out/f"), true, &mut keep_going);
        fs.clear_fault();
        let now = fs.read(&p("/out/f")).unwrap();
        assert!(
            now == old_bytes() || now == new,
            "cut {cut}: the destination is neither the old file nor the new"
        );
        assert_eq!(result.is_ok(), cut >= effects, "cut {cut}");
        assert_eq!(
            now == new,
            result.is_ok(),
            "cut {cut}: new only if it finished"
        );
        assert_eq!(
            fs.read(&p("/in/f")).unwrap(),
            new,
            "the source is untouched"
        );
    }
}

#[test]
fn a_plain_copy_cut_after_every_effect_leaves_the_name_absent_or_whole() {
    for cut in 0..=7 {
        let mut fs = replacing_world();
        let new = fs.read(&p("/in/f")).unwrap();
        fs.cut_after(cut);
        let result = fs.copy(&p("/in/f"), &p("/out/g"), false, &mut keep_going);
        fs.clear_fault();
        match fs.read(&p("/out/g")) {
            Ok(bytes) => assert_eq!(bytes, new, "cut {cut}: a part of a file under its name"),
            Err(e) => assert_eq!(e, FsError::NotFound(p("/out/g")), "cut {cut}"),
        }
        assert_eq!(result.is_ok(), fs.read(&p("/out/g")).is_ok(), "cut {cut}");
    }
}

#[test]
fn a_failed_copy_removes_its_staged_file_and_a_cancelled_one_too() {
    for point in 0..7 {
        let mut fs = replacing_world();
        fs.fail_after(point, FsError::NoSpace(p("/out/f")));
        let result = fs.copy(&p("/in/f"), &p("/out/f"), true, &mut keep_going);
        assert!(result.is_err(), "point {point}");
        assert_eq!(
            names(&fs, "/out"),
            ["f"],
            "point {point}: a staged file is left"
        );
        assert_eq!(fs.read(&p("/out/f")).unwrap(), old_bytes());
    }
    let mut fs = replacing_world();
    let result = fs.copy(&p("/in/f"), &p("/out/f"), true, &mut |b| b.bytes() < 2);
    assert_eq!(result, Err(FsError::Interrupted));
    assert_eq!(names(&fs, "/out"), ["f"]);
    assert_eq!(fs.read(&p("/out/f")).unwrap(), old_bytes());
}

proptest! {
    /// Any content, cut or failed at any effect: the destination is absent or old or whole new.
    #[test]
    fn f19_copy_is_old_or_new(
        old in proptest::collection::vec(any::<u8>(), 0..16),
        new in proptest::collection::vec(any::<u8>(), 0..16),
        point in 0u32..8,
        cut in any::<bool>(),
        replace in any::<bool>(),
    ) {
        let mut fs = MemFs::build()
            .file("/in/f", FileSpec::bytes(new.clone()))
            .file("/out/f", FileSpec::bytes(old.clone()))
            .finish()
            .unwrap();
        if cut { fs.cut_after(point) } else { fs.fail_after(point, FsError::Io) }
        let result = fs.copy(&p("/in/f"), &p("/out/f"), replace, &mut keep_going);
        fs.clear_fault();
        let now = fs.read(&p("/out/f")).unwrap();
        if replace {
            prop_assert!(now == old || now == new);
            prop_assert_eq!(result.is_ok(), now == new && (old != new || point >= 4));
        } else {
            prop_assert_eq!(&now, &old, "a copy without replace never touches a taken name");
            prop_assert!(result.is_err());
        }
        prop_assert_eq!(fs.read(&p("/in/f")).unwrap(), new);
        if !cut {
            prop_assert_eq!(names(&fs, "/out"), ["f"], "a failure leaves no staged file");
        }
    }
}

#[test]
fn a_copy_keeps_mode_group_and_modification_time() {
    for mode in [0o600, 0o755, 0o4755, 0o640] {
        let mut fs = MemFs::build()
            .file("/in/f", FileSpec::text("data").modified(Mtime::new(4242)))
            .mode("/in/f", mode)
            .owned_by("/in/f", "me", "staff")
            .folder("/out")
            .finish()
            .unwrap();
        fs.copy(&p("/in/f"), &p("/out/f"), false, &mut keep_going)
            .unwrap();
        assert_eq!(fs.mode_of(&p("/out/f")), Some(mode), "mode {mode:o}");
        assert_eq!(fs.stat(&p("/out/f")).unwrap().mtime, Mtime::new(4242));
        assert_eq!(fs.details(&p("/out/f")).unwrap().group, "staff");
        assert_ne!(
            fs.stat(&p("/out/f")).unwrap().stamp.id,
            fs.stat(&p("/in/f")).unwrap().stamp.id
        );
    }
}

#[test]
fn a_link_is_copied_as_a_link_and_never_followed() {
    let mut fs = MemFs::build()
        .file("/in/real", FileSpec::text("target contents"))
        .link_to("/in/l", "real")
        .folder("/out")
        .finish()
        .unwrap();
    fs.copy(&p("/in/l"), &p("/out/l"), false, &mut keep_going)
        .unwrap();
    assert_eq!(fs.stat(&p("/out/l")).unwrap().kind, EntryKind::Link);
    assert_eq!(fs.link_target(&p("/out/l")).as_deref(), Some("real"));
    // Replacing a link replaces the link, not what it points at.
    fs.copy(&p("/in/real"), &p("/out/l"), true, &mut keep_going)
        .unwrap();
    assert_eq!(fs.stat(&p("/out/l")).unwrap().kind, EntryKind::File);
}

#[test]
fn a_copy_that_cannot_fit_is_refused_before_anything_is_written() {
    let mut fs = MemFs::build()
        .volume("/media/usb", VolumeSpec::new("USB", Size::new(10)))
        .file("/in/f", FileSpec::text("0123456789abcdef"))
        .folder("/media/usb/in")
        .finish()
        .unwrap();
    let before = fs.effects_applied();
    assert_eq!(
        fs.copy(&p("/in/f"), &p("/media/usb/in/f"), false, &mut keep_going),
        Err(FsError::NoSpace(p("/media/usb/in/f")))
    );
    assert_eq!(fs.effects_applied(), before);
    assert!(names(&fs, "/media/usb/in").is_empty());
}

fn move_world() -> MemFs {
    MemFs::build()
        .volume("/media/usb", VolumeSpec::new("USB", Size::new(1_000_000)))
        .file(
            "/home/me/d/b.txt",
            FileSpec::text("beta").modified(Mtime::new(77)),
        )
        .mode("/home/me/d/b.txt", 0o600)
        .link_to("/home/me/d/b.link", "b.txt")
        .folder("/media/usb/in")
        .finish()
        .unwrap()
}

#[test]
fn a_link_inside_a_moved_folder_moves_and_files_keep_their_mode_and_time() {
    let mut fs = move_world();
    let req = Request {
        op: JobOp::Move,
        sources: vec![p("/home/me/d")],
        destination: p("/media/usb/in"),
    };
    let job = JobMachine::start(prepare(&fs, &req).unwrap(), kernel::Policy::default()).unwrap();
    let run = run(job, &mut fs, |_| None);
    assert!(run.finished && run.errors.is_empty(), "{:?}", run.errors);
    let link = p("/media/usb/in/d/b.link");
    assert_eq!(fs.stat(&link).unwrap().kind, EntryKind::Link);
    assert_eq!(fs.link_target(&link).as_deref(), Some("b.txt"));
    let file = p("/media/usb/in/d/b.txt");
    assert_eq!(fs.mode_of(&file), Some(0o600));
    assert_eq!(fs.stat(&file).unwrap().mtime, Mtime::new(77));
    assert!(fs.stat(&p("/home/me/d")).is_err(), "nothing is left behind");
}

#[test]
fn a_run_reports_bytes_and_a_cancelled_file_fails_without_a_trace() {
    let big = vec![b'z'; usize::try_from(COPY_CHUNK).unwrap() * 3];
    let mut fs = MemFs::build()
        .file("/in/big", FileSpec::bytes(big))
        .file("/in/small", FileSpec::text("s"))
        .folder("/out")
        .finish()
        .unwrap();
    let req = Request {
        op: JobOp::Copy,
        sources: vec![p("/in/big"), p("/in/small")],
        destination: p("/out"),
    };
    let job = JobMachine::start(prepare(&fs, &req).unwrap(), kernel::Policy::default()).unwrap();
    let mut seen = Vec::new();
    let run = run_with(job, &mut fs, |_| None, &mut |_, b| {
        seen.push(b.bytes());
        // Cancel the big file after its first chunk.
        b.bytes() != COPY_CHUNK
    });
    assert!(run.finished);
    assert_eq!(run.errors.len(), 1);
    assert_eq!(run.errors[0].1, FsError::Interrupted);
    assert_eq!(seen[0], COPY_CHUNK);
    assert_eq!(
        names(&fs, "/out"),
        ["small"],
        "no partial big file, no staged file"
    );
}
