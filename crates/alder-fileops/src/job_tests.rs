//! The job machine, through the ports on `MemFs`, with the tapes the issue asks for.

use crate::job::*;
use crate::*;
use alder_fileops_kernel as kernel;

fn p(text: &str) -> Path {
    Path::parse(text).unwrap()
}

fn request(op: JobOp, sources: &[&str], destination: &str) -> Request {
    Request {
        op,
        sources: sources.iter().map(|s| p(s)).collect(),
        destination: p(destination),
    }
}

fn names(fs: &MemFs, dir: &str) -> Vec<String> {
    fs.list(&p(dir))
        .unwrap()
        .iter()
        .map(|e| e.name.to_string())
        .collect()
}

fn read(fs: &MemFs, path: &str) -> String {
    String::from_utf8(fs.read(&p(path)).unwrap()).unwrap()
}

fn machine(fs: &MemFs, req: &Request) -> JobMachine {
    JobMachine::start(prepare(fs, req).unwrap(), kernel::Policy::default()).unwrap()
}

fn photos() -> MemFs {
    MemFs::build()
        .folder("/home/me/Pictures")
        .file("/home/me/in/a.jpg", FileSpec::text("one"))
        .file("/home/me/in/b.jpg", FileSpec::text("two"))
        .folder("/home/me/Pictures")
        .finish()
        .unwrap()
}

#[test]
fn a_copy_with_no_conflict_runs_to_the_end() {
    let mut fs = photos();
    let req = request(
        JobOp::Copy,
        &["/home/me/in/a.jpg", "/home/me/in/b.jpg"],
        "/home/me/Pictures",
    );
    let run = run(machine(&fs, &req), &mut fs, |_| None);
    assert!(run.finished);
    assert!(run.errors.is_empty());
    assert_eq!(names(&fs, "/home/me/Pictures"), ["a.jpg", "b.jpg"]);
    assert_eq!(names(&fs, "/home/me/in"), ["a.jpg", "b.jpg"]);
    let ring = progress_view(JobOp::Copy, &run.machine.progress().unwrap()).unwrap();
    assert!(matches!(ring.state, alder_view::ProgressState::Running(_)));
}

/// Mockup 15d: one identical file (skipped without asking) and one that differs (asked).
fn conflict_world() -> MemFs {
    MemFs::build()
        .file(
            "/home/me/in/same.txt",
            FileSpec::text("alike").modified(Mtime::new(10)),
        )
        .file(
            "/home/me/in/IMG_4821.txt",
            FileSpec::text("new and larger").modified(Mtime::new(30)),
        )
        .file(
            "/home/me/out/same.txt",
            FileSpec::text("alike").modified(Mtime::new(10)),
        )
        .file(
            "/home/me/out/IMG_4821.txt",
            FileSpec::text("old").modified(Mtime::new(20)),
        )
        .finish()
        .unwrap()
}

#[test]
fn a_copy_with_one_identical_and_one_differing_file_asks_only_about_the_second() {
    let fs = conflict_world();
    let req = request(
        JobOp::Copy,
        &["/home/me/in/same.txt", "/home/me/in/IMG_4821.txt"],
        "/home/me/out",
    );
    let (m, c) = step(machine(&fs, &req), Event::Pump);
    let JobCommand::Ask(question) = c else {
        panic!("{c:?}")
    };
    assert_eq!(question.name.to_string(), "IMG_4821.txt");
    assert_eq!(question.conflict, kernel::Conflict::Differs);
    assert!(!question.more);
    let dialog = question_view(&question).unwrap();
    assert_eq!(dialog.title().as_str(), "IMG_4821.txt already exists");
    let ids: Vec<&str> = dialog.choices().iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, [ACTION_KEEP_BOTH, ACTION_REPLACE, ACTION_SKIP]);
    assert_eq!(
        dialog.choices().first().unwrap().emphasis,
        alder_view::Emphasis::Primary
    );
    assert_eq!(
        dialog.choices().get(1).unwrap().emphasis,
        alder_view::Emphasis::Danger
    );
    assert!(dialog.apply_to_rest().is_none());
    let ring = progress_view(JobOp::Copy, &m.progress().unwrap()).unwrap();
    assert!(matches!(
        ring.state,
        alder_view::ProgressState::Attention(_)
    ));
}

#[test]
fn the_dialog_offers_exactly_what_the_kernel_accepts() {
    // For every conflict kind the kernel knows, each action offered is accepted by `decision`
    // and nothing else is.
    for conflict in [kernel::Conflict::Differs, kernel::Conflict::KindMismatch] {
        let offered = kernel::offered(conflict);
        let q = Question {
            entry: kernel::EntryId(0),
            conflict,
            name: Name::new("x").unwrap(),
            existing: (Size::new(1), Mtime::new(1)),
            incoming: (Size::new(2), Mtime::new(2)),
            offered,
            more: false,
        };
        for id in [ACTION_SKIP, ACTION_REPLACE, ACTION_KEEP_BOTH] {
            let pressed = alder_view::ActionId::new(id).unwrap();
            let accepted = decision(&q, &pressed, false).is_some();
            let listed = question_view(&q)
                .map(|d| d.choices().iter().any(|a| a.id == pressed))
                .unwrap_or(false);
            assert_eq!(accepted, listed, "{conflict:?} {id}");
        }
    }
}

#[test]
fn keep_both_and_replace_and_skip_each_do_what_they_say() {
    for (id, expected) in [
        (ACTION_KEEP_BOTH, ("old", "IMG_4821 (2).txt")),
        (ACTION_REPLACE, ("new and larger", "")),
        (ACTION_SKIP, ("old", "")),
    ] {
        let mut fs = conflict_world();
        let req = request(
            JobOp::Copy,
            &["/home/me/in/same.txt", "/home/me/in/IMG_4821.txt"],
            "/home/me/out",
        );
        let run = run(machine(&fs, &req), &mut fs, |q| {
            decision(q, &alder_view::ActionId::new(id).unwrap(), false)
        });
        assert!(run.finished, "{id} {:?} {:?}", run.errors, run.tape.steps);
        assert_eq!(read(&fs, "/home/me/out/IMG_4821.txt"), expected.0, "{id}");
        if !expected.1.is_empty() {
            assert_eq!(
                read(&fs, &format!("/home/me/out/{}", expected.1)),
                "new and larger"
            );
        }
        assert_eq!(read(&fs, "/home/me/out/same.txt"), "alike");
    }
}

#[test]
fn an_unanswered_conflict_changes_nothing_and_the_rest_goes_on() {
    let mut fs = conflict_world();
    fs.set_clock(Mtime::new(99));
    let req = request(
        JobOp::Copy,
        &["/home/me/in/IMG_4821.txt", "/home/me/in/same.txt"],
        "/home/me/out",
    );
    let run = run(machine(&fs, &req), &mut fs, |_| None);
    assert!(!run.finished);
    assert_eq!(read(&fs, "/home/me/out/IMG_4821.txt"), "old");
    assert_eq!(run.machine.progress().unwrap().awaiting, 1);
}

#[test]
fn do_the_same_for_the_rest_answers_later_conflicts() {
    let mut fs = MemFs::build()
        .file("/in/a", FileSpec::text("1"))
        .file("/in/b", FileSpec::text("2"))
        .file("/out/a", FileSpec::text("x"))
        .file("/out/b", FileSpec::text("y"))
        .finish()
        .unwrap();
    let req = request(JobOp::Copy, &["/in/a", "/in/b"], "/out");
    let mut asked = 0;
    let run = run(machine(&fs, &req), &mut fs, |q| {
        asked += 1;
        assert!(q.more || asked > 1);
        decision(q, &alder_view::ActionId::new(ACTION_SKIP).unwrap(), true)
    });
    assert!(run.finished);
    assert_eq!(asked, 1);
    assert_eq!(read(&fs, "/out/a"), "x");
    assert_eq!(read(&fs, "/out/b"), "y");
}

#[test]
fn a_folder_into_itself_is_refused_by_the_kernel() {
    let fs = MemFs::build()
        .file("/a/f/x", FileSpec::text("1"))
        .folder("/a/f/g")
        .finish()
        .unwrap();
    let req = request(JobOp::Copy, &["/a/f"], "/a/f/g");
    let prepared = prepare(&fs, &req).unwrap();
    assert!(JobMachine::start(prepared, kernel::Policy::default()).is_err());
}

#[test]
fn a_copied_folder_arrives_whole() {
    let mut fs = MemFs::build()
        .file("/in/d/x", FileSpec::text("1"))
        .file("/in/d/e/y", FileSpec::text("2"))
        .folder("/out")
        .finish()
        .unwrap();
    let req = request(JobOp::Copy, &["/in/d"], "/out");
    let run = run(machine(&fs, &req), &mut fs, |_| None);
    assert!(run.finished);
    assert_eq!(read(&fs, "/out/d/e/y"), "2");
    assert_eq!(read(&fs, "/in/d/e/y"), "2");
}

#[test]
fn a_move_on_one_volume_renames() {
    let mut fs = MemFs::build()
        .file("/in/a", FileSpec::text("1"))
        .folder("/out")
        .finish()
        .unwrap();
    let req = request(JobOp::Move, &["/in/a"], "/out");
    let run = run(machine(&fs, &req), &mut fs, |_| None);
    assert!(run.finished);
    assert!(
        run.tape
            .steps
            .iter()
            .all(|(_, c)| !matches!(c, JobCommand::Copy { .. } | JobCommand::Sync { .. }))
    );
    assert_eq!(names(&fs, "/out"), ["a"]);
    assert!(names(&fs, "/in").is_empty());
}

fn two_volumes() -> MemFs {
    MemFs::build()
        .volume("/media/usb", VolumeSpec::new("USB", Size::new(1_000_000)))
        .file("/home/me/a.txt", FileSpec::text("alpha"))
        .file("/home/me/d/b.txt", FileSpec::text("beta"))
        .folder("/media/usb/in")
        .finish()
        .unwrap()
}

#[test]
fn a_cross_device_move_copies_syncs_then_removes() {
    let mut fs = two_volumes();
    let req = request(
        JobOp::Move,
        &["/home/me/a.txt", "/home/me/d"],
        "/media/usb/in",
    );
    let run = run(machine(&fs, &req), &mut fs, |_| None);
    assert!(run.finished);
    assert!(run.errors.is_empty());
    assert_eq!(read(&fs, "/media/usb/in/a.txt"), "alpha");
    assert_eq!(read(&fs, "/media/usb/in/d/b.txt"), "beta");
    assert!(fs.stat(&p("/home/me/a.txt")).is_err());
    assert!(fs.stat(&p("/home/me/d")).is_err());
    let kinds: Vec<&str> = run
        .tape
        .steps
        .iter()
        .filter_map(|(_, c)| match c {
            JobCommand::Copy { .. } => Some("copy"),
            JobCommand::Sync { .. } => Some("sync"),
            JobCommand::RemoveSource { .. } => Some("remove"),
            JobCommand::MakeFolder { .. } => Some("folder"),
            _ => None,
        })
        .collect();
    assert_eq!(&kinds[..3], ["copy", "sync", "remove"]);
}

#[test]
fn a_cross_device_move_interrupted_after_each_effect_loses_nothing() {
    // Cut the world off after every number of effects; whatever happened, each file is whole in
    // at least one place and the machine reports the failure.
    let probe = {
        let mut fs = two_volumes();
        let req = request(
            JobOp::Move,
            &["/home/me/a.txt", "/home/me/d"],
            "/media/usb/in",
        );
        let _ = run(machine(&fs, &req), &mut fs, |_| None);
        fs.effects_applied()
    };
    assert!(probe > 4);
    for cut in 0..=probe {
        let mut fs = two_volumes();
        let req = request(
            JobOp::Move,
            &["/home/me/a.txt", "/home/me/d"],
            "/media/usb/in",
        );
        let m = machine(&fs, &req);
        fs.cut_after(cut);
        let run = run(m, &mut fs, |_| None);
        fs.clear_fault();
        for (src, dst, text) in [
            ("/home/me/a.txt", "/media/usb/in/a.txt", "alpha"),
            ("/home/me/d/b.txt", "/media/usb/in/d/b.txt", "beta"),
        ] {
            let here = fs.read(&p(src)).ok();
            let there = fs.read(&p(dst)).ok();
            assert!(
                here.as_deref() == Some(text.as_bytes())
                    || there.as_deref() == Some(text.as_bytes()),
                "cut {cut}: {src} is nowhere ({:?})",
                run.errors
            );
        }
        if cut < probe {
            assert!(!run.errors.is_empty() || !run.finished, "cut {cut}");
        }
    }
}

#[test]
fn trash_and_delete() {
    let mut fs = MemFs::build()
        .file("/h/a", FileSpec::text("1"))
        .file("/h/b", FileSpec::text("2"))
        .finish()
        .unwrap();
    let req = request(JobOp::Trash, &["/h/a"], "/");
    let ran = run(machine(&fs, &req), &mut fs, |_| None);
    assert!(ran.finished);
    assert_eq!(names(&fs, "/h"), ["b"]);
    assert_eq!(fs.count().unwrap(), 1);
    let req = request(
        JobOp::Delete(kernel::DeletePermit::confirmed()),
        &["/h/b"],
        "/",
    );
    let ran = run(machine(&fs, &req), &mut fs, |_| None);
    assert!(ran.finished);
    assert!(names(&fs, "/h").is_empty());
    assert_eq!(fs.count().unwrap(), 1);
}

#[test]
fn a_failed_effect_is_reported_and_the_job_goes_on() {
    let mut fs = photos();
    let req = request(
        JobOp::Copy,
        &["/home/me/in/a.jpg", "/home/me/in/b.jpg"],
        "/home/me/Pictures",
    );
    let m = machine(&fs, &req);
    fs.fail_after(0, FsError::Io);
    let run = run(m, &mut fs, |_| None);
    assert!(run.finished);
    assert_eq!(run.errors.len(), 1);
    assert_eq!(run.machine.progress().unwrap().failed, 1);
}

#[test]
fn a_tape_replays_exactly() {
    let mut fs = conflict_world();
    let req = request(
        JobOp::Copy,
        &["/home/me/in/same.txt", "/home/me/in/IMG_4821.txt"],
        "/home/me/out",
    );
    let fresh = machine(&fs, &req);
    let ran = run(fresh.clone(), &mut fs, |q| {
        decision(
            q,
            &alder_view::ActionId::new(ACTION_KEEP_BOTH).unwrap(),
            false,
        )
    });
    let events: Vec<Event> = ran.tape.steps.iter().map(|(e, _)| *e).collect();
    let commands: Vec<JobCommand> = ran.tape.steps.iter().map(|(_, c)| c.clone()).collect();
    assert_eq!(replay(fresh, &events), commands);
}

#[test]
fn the_machine_is_total_on_nonsense() {
    let fs = photos();
    let req = request(JobOp::Copy, &["/home/me/in/a.jpg"], "/home/me/Pictures");
    let mut m = machine(&fs, &req);
    for n in 0..8u32 {
        for event in [
            Event::Completed(kernel::EntryId(n)),
            Event::Synced(kernel::EntryId(n)),
            Event::Failed(kernel::EntryId(n)),
            Event::Lost(kernel::EntryId(n)),
            Event::Answered(kernel::EntryId(n), kernel::Answer::Skip),
            Event::Pump,
        ] {
            let (next, _) = step(m, event);
            m = next;
        }
    }
}

/// #803: a drive pulled out in the middle of a copy. The first file is whole on the stick, the
/// second fails, the rest are not tried, and the one reason is the run's. Nothing at the source
/// changes.
#[test]
fn a_pulled_drive_stops_the_rest_at_once() {
    let mut builder = MemFs::build()
        .device(DeviceSpec::new("STICK", DeviceKind::Drive, Size::new(1_000_000)).mounted());
    for name in ["a", "b", "c", "d", "e"] {
        builder = builder.file(&format!("/home/me/in/{name}.jpg"), FileSpec::text(name));
    }
    let mut fs = builder.finish().unwrap();
    let id = fs.devices().unwrap()[0].id;
    let sources = ["a", "b", "c", "d", "e"].map(|n| format!("/home/me/in/{n}.jpg"));
    let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
    let req = request(JobOp::Copy, &sources, "/run/media/me/STICK");
    let mut m = machine(&fs, &req);
    let mut event = Event::Pump;
    let mut copies = 0;
    let mut errors = Vec::new();
    let mut lost = None;
    for _ in 0..60 {
        let (next, command) = step(m, event);
        m = next;
        if matches!(command, JobCommand::Finished) {
            break;
        }
        if matches!(command, JobCommand::Copy { .. }) {
            copies += 1;
            if copies == 2 {
                fs.pull_out(id).unwrap();
            }
        }
        event = match execute(&mut fs, &command) {
            Some(done) => {
                let mut event = done.event;
                if let Some((entry, error)) = done.error {
                    if m.place_gone(&fs, entry, &error) {
                        event = Event::Lost(entry);
                        lost = Some(entry);
                    }
                    errors.push(error);
                }
                event
            }
            None => Event::Pump,
        };
    }
    assert_eq!(copies, 2, "no copy was tried after the drive went");
    assert_eq!(errors.len(), 1, "one reason, not one per file: {errors:?}");
    assert!(lost.is_some());
    let ring = m.progress().unwrap();
    assert_eq!((ring.done, ring.failed, ring.skipped), (1, 1, 3));
    assert_eq!(
        names(&fs, "/home/me/in"),
        ["a.jpg", "b.jpg", "c.jpg", "d.jpg", "e.jpg"]
    );
}

/// A file that is simply missing is that file's failure, not the place's.
#[test]
fn a_missing_file_does_not_stop_the_others() {
    let mut fs = photos();
    let req = request(
        JobOp::Copy,
        &["/home/me/in/a.jpg", "/home/me/in/b.jpg"],
        "/home/me/Pictures",
    );
    let m = machine(&fs, &req);
    fs.remove(&p("/home/me/in/a.jpg")).unwrap();
    let ran = run(m, &mut fs, |_| None);
    assert_eq!(ran.errors.len(), 1);
    assert!(ran.place_lost.is_none());
    assert_eq!(names(&fs, "/home/me/Pictures"), ["b.jpg"]);
}

/// A place that never worked is not "gone": a read-only destination refuses the first file and
/// the rest alike, and each is reported. One that worked and then refuses five in a row is.
#[test]
fn a_place_that_worked_and_then_refuses_everything_is_taken_as_gone() {
    let refused = FsError::PermissionDenied(p("/run/media/me/STICK/x"));
    let mut never = Streak::default();
    assert!((0..20).all(|_| !never.saw(Some(&refused))));
    let mut was = Streak::default();
    assert!(!was.saw(None));
    for _ in 0..FAILURES_BEFORE_GONE - 1 {
        assert!(!was.saw(Some(&refused)));
    }
    assert!(was.saw(Some(&refused)));
    // One success in between starts the count again.
    let mut flaky = Streak::default();
    for _ in 0..4 {
        assert!(!flaky.saw(Some(&refused)));
        assert!(!flaky.saw(None));
    }
}

/// #849: a copy to a stick says done only for what is durable. The power fails after every
/// number of effects; whatever the machine had counted as done is there, whole, afterwards.
#[test]
fn a_copy_to_a_stick_is_durable_before_it_is_done() {
    let world = || {
        MemFs::build()
            .device(DeviceSpec::new("STICK", DeviceKind::Drive, Size::new(1_000_000)).mounted())
            .file("/home/me/in/a.txt", FileSpec::text("alpha"))
            .file("/home/me/in/d/b.txt", FileSpec::text("beta"))
            .file("/home/me/in/d/e/c.txt", FileSpec::text("gamma"))
            .finish()
            .unwrap()
    };
    let req = request(JobOp::Copy, &["/home/me/in"], "/run/media/me/STICK");
    let probe = {
        let mut fs = world();
        let _ = run(machine(&fs, &req), &mut fs, |_| None);
        fs.effects_applied()
    };
    assert!(probe > 6);
    for cut in 0..=probe {
        let mut fs = world();
        let m = machine(&fs, &req);
        fs.cut_after(cut);
        let ran = run(m, &mut fs, |_| None);
        let done = ran.machine.progress().map_or(0, |p| p.done);
        fs.power_loss();
        let mut present = 0;
        for (path, text) in [
            ("/run/media/me/STICK/in", None),
            ("/run/media/me/STICK/in/a.txt", Some("alpha")),
            ("/run/media/me/STICK/in/d", None),
            ("/run/media/me/STICK/in/d/b.txt", Some("beta")),
            ("/run/media/me/STICK/in/d/e", None),
            ("/run/media/me/STICK/in/d/e/c.txt", Some("gamma")),
        ] {
            match (fs.stat(&p(path)), text) {
                (Ok(_), None) => present += 1,
                (Ok(_), Some(t)) => {
                    assert_eq!(read(&fs, path), t, "cut {cut}: {path} is partial");
                    present += 1;
                }
                (Err(_), _) => {}
            }
        }
        assert!(
            present >= done,
            "cut {cut}: {done} entries were counted done, {present} survived the power loss"
        );
        // The sources are never touched by a copy.
        assert_eq!(read(&fs, "/home/me/in/a.txt"), "alpha");
    }
}
