use super::jobs::*;
use alder_domain::{Timestamp, UtcOffset};
use alder_fileops::job::{self, JobOp, Reply, Request};
use alder_fileops::{
    FileSpec, FsError, JobId, MemFs, Path, Size, Trash, Tree, VolumeSpec, WriteMode,
};
use alder_view::ActionId;
use proptest::prelude::*;
use std::error::Error;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

fn p(text: &str) -> Path {
    Path::parse(text).expect("a test path")
}

fn t(ms: u64) -> Timestamp {
    Timestamp::from_millis(ms)
}

fn world() -> MemFs {
    MemFs::build()
        .volume("/", VolumeSpec::new("Laptop", Size::new(1_000_000_000)))
        .folder("/dest")
        .folder("/src")
        .file("/src/a.txt", FileSpec::text("alpha"))
        .file("/src/same.txt", FileSpec::text("same"))
        .file("/dest/same.txt", FileSpec::text("same"))
        .file("/src/diff.txt", FileSpec::text("new bytes"))
        .file("/dest/diff.txt", FileSpec::text("old"))
        .file("/src/z.txt", FileSpec::text("zeta"))
        .finish()
        .expect("a test world")
}

fn copy_request() -> Request {
    Request {
        op: JobOp::Copy,
        sources: ["a.txt", "same.txt", "diff.txt", "z.txt"]
            .map(|n| p(&format!("/src/{n}")))
            .to_vec(),
        destination: p("/dest"),
    }
}

/// Pumps until the job waits or ends.
fn run_to_rest(job: &mut Job, fs: &mut MemFs) -> Pumped {
    for _ in 0..500 {
        match job.pump(fs, t(0)) {
            Pumped::Go => {}
            other => return other,
        }
    }
    Pumped::Go
}

fn press(question: &job::Question, id: &str, rest: bool) -> Reply {
    job::decision(question, &ActionId::new(id).expect("an id"), rest)
}

fn text_of(fs: &MemFs, path: &str) -> String {
    String::from_utf8(fs.read(&p(path)).expect("a file")).expect("text")
}

#[test]
fn a_deferred_job_shows_preparing_at_once_and_reads_the_world_on_its_first_pump() -> TestResult {
    let mut fs = world();
    let mut jobs = Jobs::default();
    let (mut job, link) = jobs.begin_deferred(&copy_request(), t(0));
    // Nothing has been looked at: no progress to count, and nothing in the destination yet.
    let shown = jobs.snapshots();
    assert_eq!(shown[0].phase, Phase::Preparing);
    assert!(shown[0].progress.is_none());
    assert!(jobs.busy());
    let view = jobs.view(t(0), UtcOffset::UTC)?;
    assert_eq!(view.rows.len(), 1);
    assert_eq!(
        view.rows[0].progress.label.as_str(),
        "Preparing to copy to dest"
    );
    assert_eq!(
        view.rows[0].progress.state,
        alder_view::ProgressState::Indeterminate
    );
    assert!(view.ring.is_some());
    assert!(fs.stat(&p("/dest/a.txt")).is_err());
    // The first pump reads the sources and starts the machine; the rest is a normal job.
    assert_eq!(job.pump(&mut fs, t(0)), Pumped::Go);
    link.publish(&job);
    let running = jobs.snapshots();
    assert_eq!(running[0].phase, Phase::Running);
    assert_eq!(running[0].progress.map(|p| p.total), Some(4));
    assert_eq!(run_to_rest(&mut job, &mut fs), Pumped::Waiting);
    let q = job.snapshot().waiting[0].clone();
    job.receive(Message::Answer(q.entry, press(&q, job::ACTION_SKIP, false)));
    assert_eq!(run_to_rest(&mut job, &mut fs), Pumped::Over);
    assert_eq!(job.snapshot().phase, Phase::Finished);
    assert_eq!(text_of(&fs, "/dest/a.txt"), "alpha");
    assert_eq!(text_of(&fs, "/dest/diff.txt"), "old");
    Ok(())
}

#[test]
fn a_deferred_job_that_cannot_start_ends_with_the_reason_and_changes_nothing() -> TestResult {
    let mut fs = world();
    let mut jobs = Jobs::default();
    let mut request = copy_request();
    request.sources = vec![p("/src/missing.txt")];
    let (mut job, link) = jobs.begin_deferred(&request, t(0));
    assert_eq!(run_to_rest(&mut job, &mut fs), Pumped::Over);
    link.publish(&job);
    assert_eq!(job.snapshot().phase, Phase::Cancelled);
    let settled = jobs.poll(t(1));
    assert_eq!(settled.len(), 1);
    assert!(
        settled[0]
            .failure
            .as_deref()
            .is_some_and(|f| f.starts_with("Cannot start")),
        "{settled:?}"
    );
    assert!(!settled[0].touched && !settled[0].undoable);
    assert!(!jobs.busy());
    // A folder into itself is refused the same way.
    let mut into_itself = copy_request();
    into_itself.sources = vec![p("/src")];
    into_itself.destination = p("/src");
    let (mut job, link) = jobs.begin_deferred(&into_itself, t(2));
    assert_eq!(run_to_rest(&mut job, &mut fs), Pumped::Over);
    link.publish(&job);
    let settled = jobs.poll(t(3));
    assert_eq!(
        settled[0].failure.as_deref(),
        Some("That cannot be done: a folder cannot go into itself.")
    );
    Ok(())
}

#[test]
fn cancelling_a_job_that_is_still_preparing_reads_nothing_and_copies_nothing() -> TestResult {
    let mut fs = world();
    let mut jobs = Jobs::default();
    let (mut job, link) = jobs.begin_deferred(&copy_request(), t(0));
    let id = jobs.snapshots()[0].id;
    assert!(jobs.control(id, Message::Cancel));
    assert_eq!(run_to_rest(&mut job, &mut fs), Pumped::Over);
    link.publish(&job);
    assert_eq!(job.snapshot().phase, Phase::Cancelled);
    assert!(
        job.snapshot()
            .outcome
            .as_ref()
            .is_some_and(|o| o.done.is_empty())
    );
    assert!(fs.stat(&p("/dest/a.txt")).is_err());
    assert_eq!(jobs.poll(t(1)).len(), 1);
    assert!(!jobs.busy());
    Ok(())
}

#[test]
fn pausing_a_job_while_preparing_holds_it_in_paused_after_the_walk() -> TestResult {
    let mut fs = world();
    let mut jobs = Jobs::default();
    let (mut job, link) = jobs.begin_deferred(&copy_request(), t(0));
    job.receive(Message::Pause);
    assert_eq!(job.pump(&mut fs, t(0)), Pumped::Go);
    link.publish(&job);
    assert_eq!(job.snapshot().phase, Phase::Paused);
    assert_eq!(job.pump(&mut fs, t(0)), Pumped::Waiting);
    assert!(fs.stat(&p("/dest/a.txt")).is_err());
    job.receive(Message::Resume);
    assert_eq!(run_to_rest(&mut job, &mut fs), Pumped::Waiting);
    assert_eq!(text_of(&fs, "/dest/a.txt"), "alpha");
    Ok(())
}

#[test]
fn a_conflict_is_asked_while_the_rest_goes_on_and_identical_files_are_skipped() -> TestResult {
    let mut fs = world();
    let (mut job, _h, _l) =
        start(&fs, JobId::new(1), &copy_request(), t(0)).map_err(|e| format!("{e:?}"))?;
    assert_eq!(run_to_rest(&mut job, &mut fs), Pumped::Waiting);
    // The others arrived without waiting for the answer.
    assert_eq!(text_of(&fs, "/dest/a.txt"), "alpha");
    assert_eq!(text_of(&fs, "/dest/z.txt"), "zeta");
    assert_eq!(text_of(&fs, "/dest/diff.txt"), "old");
    let waiting = job.snapshot().waiting.clone();
    assert_eq!(waiting.len(), 1);
    let q = &waiting[0];
    assert_eq!(q.name.as_str(), "diff.txt");
    // Identical: skipped by content, counted, never asked.
    let progress = job.snapshot().progress.ok_or("progress")?;
    assert_eq!((progress.skipped, progress.awaiting), (1, 1));
    job.receive(Message::Answer(
        q.entry,
        press(q, job::ACTION_KEEP_BOTH, false),
    ));
    assert_eq!(run_to_rest(&mut job, &mut fs), Pumped::Over);
    assert_eq!(text_of(&fs, "/dest/diff.txt"), "old");
    let names: Vec<_> = fs
        .list(&p("/dest"))?
        .into_iter()
        .map(|e| e.name.to_string())
        .collect();
    assert_eq!(names.len(), 5, "{names:?}");
    assert_eq!(job.snapshot().phase, Phase::Finished);
    Ok(())
}

#[test]
fn replace_swaps_the_file_and_skip_leaves_it() -> TestResult {
    for (button, expect) in [
        (job::ACTION_REPLACE, "new bytes"),
        (job::ACTION_SKIP, "old"),
    ] {
        let mut fs = world();
        let (mut job, ..) =
            start(&fs, JobId::new(1), &copy_request(), t(0)).map_err(|e| format!("{e:?}"))?;
        assert_eq!(run_to_rest(&mut job, &mut fs), Pumped::Waiting);
        let q = job.snapshot().waiting[0].clone();
        job.receive(Message::Answer(q.entry, press(&q, button, false)));
        assert_eq!(run_to_rest(&mut job, &mut fs), Pumped::Over);
        assert_eq!(text_of(&fs, "/dest/diff.txt"), expect);
        assert_eq!(
            job.snapshot().skipped_by_you,
            usize::from(button == job::ACTION_SKIP)
        );
    }
    Ok(())
}

#[test]
fn do_the_same_for_the_rest_answers_later_conflicts() -> TestResult {
    let mut fs = world();
    for n in ["x", "y"] {
        fs.write(
            &p(&format!("/src/{n}.bin")),
            n.as_bytes(),
            WriteMode::CreateNew,
        )?;
        fs.write(
            &p(&format!("/dest/{n}.bin")),
            b"other",
            WriteMode::CreateNew,
        )?;
    }
    let mut request = copy_request();
    request.sources.push(p("/src/x.bin"));
    request.sources.push(p("/src/y.bin"));
    let (mut job, ..) = start(&fs, JobId::new(1), &request, t(0)).map_err(|e| format!("{e:?}"))?;
    assert_eq!(run_to_rest(&mut job, &mut fs), Pumped::Waiting);
    let q = job.snapshot().waiting[0].clone();
    job.receive(Message::Answer(q.entry, press(&q, job::ACTION_SKIP, true)));
    let end = run_to_rest(&mut job, &mut fs);
    assert_eq!(end, Pumped::Over);
    assert_eq!(text_of(&fs, "/dest/x.bin"), "other");
    assert_eq!(text_of(&fs, "/dest/diff.txt"), "old");
    Ok(())
}

#[test]
fn cancel_leaves_only_whole_files_and_removes_no_source() -> TestResult {
    let mut fs = world();
    let (mut job, ..) =
        start(&fs, JobId::new(1), &copy_request(), t(0)).map_err(|e| format!("{e:?}"))?;
    // One effect, then cancel.
    for _ in 0..3 {
        job.pump(&mut fs, t(0));
    }
    job.receive(Message::Cancel);
    assert_eq!(run_to_rest(&mut job, &mut fs), Pumped::Over);
    assert_eq!(job.snapshot().phase, Phase::Cancelled);
    for e in fs.list(&p("/dest"))? {
        assert!(
            !e.name.as_str().starts_with('.'),
            "a staged file is left: {}",
            e.name
        );
    }
    for n in ["a.txt", "same.txt", "diff.txt", "z.txt"] {
        assert!(fs.stat(&p(&format!("/src/{n}"))).is_ok());
    }
    assert_eq!(text_of(&fs, "/dest/diff.txt"), "old");
    Ok(())
}

#[test]
fn a_cross_device_move_keeps_the_source_until_its_copy_is_durable() -> TestResult {
    let mut fs = MemFs::build()
        .volume("/", VolumeSpec::new("Laptop", Size::new(1_000_000_000)))
        .volume(
            "/media/stick",
            VolumeSpec::new("STICK", Size::new(1_000_000_000)).ejectable(),
        )
        .file("/src/a.txt", FileSpec::text("alpha"))
        .folder("/media/stick/in")
        .finish()?;
    let request = Request {
        op: JobOp::Move,
        sources: vec![p("/src/a.txt")],
        destination: p("/media/stick/in"),
    };
    let (mut job, ..) = start(&fs, JobId::new(1), &request, t(0)).map_err(|e| format!("{e:?}"))?;
    let mut seen_both = false;
    while job.pump(&mut fs, t(0)) == Pumped::Go {
        seen_both |=
            fs.stat(&p("/src/a.txt")).is_ok() && fs.stat(&p("/media/stick/in/a.txt")).is_ok();
    }
    assert!(seen_both, "the source was removed before the copy existed");
    assert!(fs.stat(&p("/src/a.txt")).is_err());
    assert_eq!(text_of(&fs, "/media/stick/in/a.txt"), "alpha");
    Ok(())
}

#[test]
fn pause_stops_between_files_and_resume_goes_on() -> TestResult {
    let mut fs = world();
    let (mut job, ..) =
        start(&fs, JobId::new(1), &copy_request(), t(0)).map_err(|e| format!("{e:?}"))?;
    job.receive(Message::Pause);
    assert_eq!(job.snapshot().phase, Phase::Paused);
    assert_eq!(job.pump(&mut fs, t(0)), Pumped::Waiting);
    assert!(fs.stat(&p("/dest/a.txt")).is_err());
    job.receive(Message::Resume);
    assert_eq!(run_to_rest(&mut job, &mut fs), Pumped::Waiting);
    assert_eq!(text_of(&fs, "/dest/a.txt"), "alpha");
    Ok(())
}

/// Runs a request to its end on a thread, as the edge does, and gives the world back.
fn run(jobs: &mut Jobs, mut fs: MemFs, request: &Request) -> TestResult<MemFs> {
    let (job, link) = jobs
        .begin(&fs, request, t(0))
        .map_err(|e| format!("{e:?}"))?;
    let thread = std::thread::spawn(move || {
        drive(job, &mut fs, &link, &|| Timestamp::from_millis(10_000));
        fs
    });
    Ok(thread
        .join()
        .map_err(|e| format!("the job panicked: {e:?}"))?)
}

#[test]
fn trash_then_undo_restores_exactly_and_refuses_when_the_world_changed() -> TestResult {
    let mut jobs = Jobs::new();
    let fs = world();
    let before = fs.stat(&p("/src/a.txt"))?;
    let mut fs = run(
        &mut jobs,
        fs,
        &Request {
            op: JobOp::Trash,
            sources: vec![p("/src/a.txt")],
            destination: p("/src"),
        },
    )?;
    assert!(fs.stat(&p("/src/a.txt")).is_err());
    let settled = jobs.poll(t(20_000));
    assert_eq!(settled.len(), 1);
    assert!(!jobs.busy());
    let toast = jobs.toast()?.ok_or("no toast")?;
    assert_eq!(toast.text.as_str(), "Moved 1 item to Trash");
    assert_eq!(jobs.undo(&mut fs)?, 1);
    assert_eq!(fs.stat(&p("/src/a.txt"))?.stamp.id, before.stamp.id);

    // The same again, but something took the old place meanwhile: refused, nothing changed.
    let mut fs = run(
        &mut jobs,
        fs,
        &Request {
            op: JobOp::Trash,
            sources: vec![p("/src/a.txt")],
            destination: p("/src"),
        },
    )?;
    jobs.poll(t(30_000));
    fs.write(&p("/src/a.txt"), b"someone else", WriteMode::CreateNew)?;
    assert!(jobs.undo(&mut fs).is_err());
    assert_eq!(text_of(&fs, "/src/a.txt"), "someone else");
    assert_eq!(fs.items()?.len(), 1);
    Ok(())
}

#[test]
fn a_same_device_move_is_undone_by_its_journal() -> TestResult {
    let mut jobs = Jobs::new();
    let mut fs = run(
        &mut jobs,
        world(),
        &Request {
            op: JobOp::Move,
            sources: vec![p("/src/a.txt")],
            destination: p("/dest"),
        },
    )?;
    jobs.poll(t(20_000));
    assert!(fs.stat(&p("/dest/a.txt")).is_ok());
    jobs.undo(&mut fs)?;
    assert!(fs.stat(&p("/src/a.txt")).is_ok() && fs.stat(&p("/dest/a.txt")).is_err());
    Ok(())
}

#[test]
fn rename_says_why_in_words_and_can_be_undone() -> TestResult {
    let mut jobs = Jobs::new();
    let mut fs = world();
    let a = p("/src/a.txt");
    assert_eq!(jobs.rename(&mut fs, &a, ""), Err(RenameRefusal::Empty));
    assert_eq!(jobs.rename(&mut fs, &a, ".."), Err(RenameRefusal::Empty));
    assert_eq!(
        jobs.rename(&mut fs, &a, "x/y"),
        Err(RenameRefusal::Separator)
    );
    let taken = jobs.rename(&mut fs, &a, "z.txt").expect_err("taken");
    assert_eq!(
        taken.to_string(),
        "“z.txt” is already taken in this folder."
    );
    assert_eq!(jobs.rename(&mut fs, &a, "a.txt"), Ok(()));
    assert_eq!(jobs.toast()?, None);
    assert_eq!(jobs.rename(&mut fs, &a, "b.txt"), Ok(()));
    assert_eq!(
        jobs.toast()?.ok_or("toast")?.text.as_str(),
        "Renamed a.txt to b.txt"
    );
    jobs.undo(&mut fs)?;
    assert!(fs.stat(&a).is_ok());
    Ok(())
}

#[test]
fn after_an_undo_the_earlier_action_has_no_age_rather_than_the_epoch() -> TestResult {
    let mut jobs = Jobs::new();
    let mut fs = world();
    assert_eq!(jobs.rename(&mut fs, &p("/src/a.txt"), "b.txt"), Ok(()));
    assert_eq!(jobs.rename(&mut fs, &p("/src/b.txt"), "c.txt"), Ok(()));
    jobs.undo(&mut fs)?;
    let view = jobs.view(t(1_800_000_000_000), UtcOffset::UTC)?;
    let recent = view
        .recent
        .as_ref()
        .ok_or("the earlier rename can still be undone")?;
    assert_eq!(recent.toast.text.as_str(), "Renamed a.txt to b.txt");
    assert_eq!(recent.age.as_str(), "");
    Ok(())
}

#[test]
fn a_view_shows_the_question_inside_the_job_and_the_ring_asks_for_attention() -> TestResult {
    let mut jobs = Jobs::new();
    let fs = world();
    let (job, link) = jobs
        .begin(&fs, &copy_request(), t(0))
        .map_err(|e| format!("{e:?}"))?;
    let thread = std::thread::spawn(move || {
        let mut fs = world();
        drive(job, &mut fs, &link, &|| Timestamp::from_millis(2_000))
    });
    let view = loop {
        let v = jobs.view(t(2_000), UtcOffset::UTC)?;
        if v.rows.iter().any(|r| r.ask.is_some()) {
            break v;
        }
        std::thread::yield_now();
    };
    let row = view.rows.last().ok_or("no row")?;
    let ask = row.ask.as_ref().ok_or("no ask")?;
    assert_eq!(ask.conflict.title().as_str(), "diff.txt differs");
    assert_eq!(
        ask.identical.as_ref().ok_or("identical")?.as_str(),
        "1 is identical byte for byte: it is skipped"
    );
    assert_eq!(ask.heading.as_str(), "1 item is already in dest");
    assert!(matches!(
        view.ring.as_ref().ok_or("ring")?.state,
        alder_view::ProgressState::Attention(_)
    ));
    assert_eq!(ask.conflict.choices().len(), 3);
    assert!(jobs.answer(
        row.id,
        &ask.question,
        &ActionId::new(job::ACTION_KEEP_BOTH)?,
        false
    ));
    let end = thread.join().map_err(|e| format!("panic: {e:?}"))?;
    assert_eq!(end.phase, Phase::Finished);
    Ok(())
}

#[test]
fn a_paused_job_says_paused_and_shows_no_speed_or_time_left() -> TestResult {
    let mut jobs = Jobs::new();
    let fs = world();
    let (job, link) = jobs
        .begin(&fs, &copy_request(), t(0))
        .map_err(|e| format!("{e:?}"))?;
    let thread = std::thread::spawn(move || {
        let mut fs = world();
        drive(job, &mut fs, &link, &|| Timestamp::from_millis(2_000))
    });
    // The copy goes on until the conflict is asked; five seconds in, it shows a speed.
    let (id, moving) = loop {
        let v = jobs.view(t(5_000), UtcOffset::UTC)?;
        if let Some(row) = v.rows.iter().find(|r| r.ask.is_some()) {
            break (row.id, row.progress.detail.clone().ok_or("detail")?);
        }
        std::thread::yield_now();
    };
    assert!(moving.as_str().contains("/s"), "{moving:?}");
    assert!(!moving.as_str().contains("Paused"), "{moving:?}");
    assert!(jobs.control(id, Message::Pause));
    let paused = loop {
        let v = jobs.view(t(5_000), UtcOffset::UTC)?;
        let row = v.rows.first().ok_or("no row")?;
        if row.pause.id.as_str() == ACTION_RESUME {
            break row.progress.detail.clone().ok_or("detail")?;
        }
        std::thread::yield_now();
    };
    assert!(paused.as_str().ends_with("Paused"), "{paused:?}");
    assert!(
        !paused.as_str().contains("/s") && !paused.as_str().contains("left"),
        "{paused:?}"
    );
    assert!(jobs.control(id, Message::Cancel));
    thread.join().map_err(|e| format!("panic: {e:?}"))?;
    Ok(())
}

#[test]
fn delete_asks_first_and_only_its_confirm_button_makes_a_request() -> TestResult {
    let mut jobs = Jobs::new();
    let here = p("/src");
    let Next::Ask(ask) = jobs.intent(Intent::Delete(vec![p("/src/a.txt")]), &here) else {
        return Err("Shift+Delete must ask".into());
    };
    let dialog = ask.view()?;
    assert_eq!(dialog.confirm().text.as_str(), "Delete permanently");
    assert_eq!(ask.clone().answer(&ActionId::new(ACTION_KEEP)?), None);
    assert_eq!(ask.clone().answer(&ActionId::new("anything")?), None);
    let request = ask
        .answer(&ActionId::new(ACTION_DELETE)?)
        .ok_or("no request")?;
    assert!(matches!(request.op, JobOp::Delete(_)));
    // Delete is to the Trash and needs no question.
    assert!(matches!(
        jobs.intent(Intent::Trash(vec![p("/src/a.txt")]), &here),
        Next::Start(Request {
            op: JobOp::Trash,
            ..
        })
    ));
    Ok(())
}

#[test]
fn a_volume_without_a_trash_asks_before_deleting() -> TestResult {
    let mut jobs = Jobs::new();
    let fs = MemFs::build()
        .volume("/", VolumeSpec::new("Laptop", Size::new(1_000_000_000)))
        .volume(
            "/media/net",
            VolumeSpec::new("NET", Size::new(1_000_000)).without_trash(),
        )
        .file("/media/net/a.txt", FileSpec::text("a"))
        .finish()?;
    let fs = run(
        &mut jobs,
        fs,
        &Request {
            op: JobOp::Trash,
            sources: vec![p("/media/net/a.txt")],
            destination: p("/media/net"),
        },
    )?;
    let settled = jobs.poll(t(1));
    let ask = settled
        .into_iter()
        .next()
        .and_then(|s| s.ask)
        .ok_or("no question")?;
    assert!(
        ask.view()?
            .title()
            .as_str()
            .starts_with("There is no Trash here for “a.txt”")
    );
    assert!(fs.stat(&p("/media/net/a.txt")).is_ok());
    Ok(())
}

#[test]
fn paste_copies_or_moves_into_the_folder_shown() {
    let mut jobs = Jobs::new();
    let here = p("/dest");
    assert_eq!(jobs.intent(Intent::Paste, &here), Next::Nothing);
    jobs.intent(Intent::Copy(vec![p("/src/a.txt")]), &here);
    let Next::Start(r) = jobs.intent(Intent::Paste, &here) else {
        panic!("copy")
    };
    assert_eq!((r.op, r.destination.clone()), (JobOp::Copy, here.clone()));
    // A copy can be pasted again; a cut only once.
    assert!(matches!(jobs.intent(Intent::Paste, &here), Next::Start(_)));
    jobs.intent(Intent::Cut(vec![p("/src/a.txt")]), &here);
    let Next::Start(r) = jobs.intent(Intent::Paste, &here) else {
        panic!("move")
    };
    assert_eq!(r.op, JobOp::Move);
    assert_eq!(jobs.intent(Intent::Paste, &here), Next::Nothing);
}

/// A real question from a real run, so its `offered` is the kernel's own.
fn question(entry: u32, replace: bool, skip: bool, keep_both: bool) -> job::Question {
    let mut fs = world();
    let (mut job, ..) = start(&fs, JobId::new(1), &copy_request(), t(0)).expect("a job");
    run_to_rest(&mut job, &mut fs);
    let mut q = job.snapshot().waiting[0].clone();
    q.entry = job::JobEntry(entry);
    q.offered.replace = replace;
    q.offered.skip = skip;
    q.offered.keep_both = keep_both;
    q
}

proptest! {
    /// FL5 `fl5_destroying_needs_the_dialog`: a permit exists only as the answer to the question
    /// for that entry. A Replace answer needs the Replace button of that question and carries
    /// that entry's permit; a delete request needs the confirm button of its own dialog and
    /// names exactly the paths it asked about; no intent starts a destroying job by itself.
    #[test]
    fn fl5_destroying_needs_the_dialog(
        entry in 0u32..50,
        flags in (prop::bool::ANY, prop::bool::ANY, prop::bool::ANY),
        button in prop::sample::select(vec![
            job::ACTION_SKIP, job::ACTION_REPLACE, job::ACTION_KEEP_BOTH, ACTION_DELETE,
            ACTION_KEEP, ACTION_CANCEL, "other",
        ]),
        rest in prop::bool::ANY,
        names in prop::collection::vec("[a-z]{1,6}", 0..5),
    ) {
        let q = question(entry, flags.0, flags.1, flags.2);
        let id = ActionId::new(button).expect("id");
        if let Some((answer, rest_answer)) = job::decision(&q, &id, rest) {
            if let job::Answer::Replace(permit) = answer {
                prop_assert_eq!(button, job::ACTION_REPLACE);
                prop_assert!(q.offered.replace);
                prop_assert_eq!(permit, job::ReplacePermit::Entry(q.entry));
            }
            if matches!(rest_answer, Some(job::Rest::Replace(_))) {
                prop_assert!(rest && button == job::ACTION_REPLACE);
            }
        } else {
            let offered = match button {
                job::ACTION_SKIP => q.offered.skip,
                job::ACTION_REPLACE => q.offered.replace,
                job::ACTION_KEEP_BOTH => q.offered.keep_both,
                _ => false,
            };
            prop_assert!(!offered, "an offered answer was refused");
        }

        let paths: Vec<Path> = names.iter().map(|n| p(&format!("/src/{n}"))).collect();
        let mut jobs = Jobs::new();
        for intent in [
            Intent::Copy(paths.clone()), Intent::Cut(paths.clone()), Intent::Paste,
            Intent::Trash(paths.clone()), Intent::Delete(paths.clone()),
        ] {
            let next = jobs.intent(intent.clone(), &p("/dest"));
            if let Next::Start(r) = &next {
                prop_assert!(!matches!(r.op, JobOp::Delete(_)), "{intent:?} started a delete");
            }
            if let (Intent::Delete(_), Next::Ask(ask)) = (&intent, &next) {
                prop_assert_eq!(ask.paths(), paths.as_slice());
                prop_assert!(ask.clone().answer(&id).is_some() == (button == ACTION_DELETE));
                if let Some(r) = ask.clone().answer(&id) {
                    prop_assert_eq!(r.sources, paths.clone());
                }
            }
        }
    }
}

#[test]
fn a_dropped_window_cancels_a_waiting_job() -> TestResult {
    let mut jobs = Jobs::new();
    let (job, link) = jobs
        .begin(&world(), &copy_request(), t(0))
        .map_err(|e| format!("{e:?}"))?;
    let thread = std::thread::spawn(move || {
        let mut fs = world();
        drive(job, &mut fs, &link, &|| Timestamp::from_millis(1))
    });
    // Wait for the question, then drop every handle.
    while !jobs.snapshots().iter().any(|s| !s.waiting.is_empty()) {
        std::thread::yield_now();
    }
    drop(jobs);
    let end = thread.join().map_err(|e| format!("panic: {e:?}"))?;
    assert_eq!(end.phase, Phase::Cancelled);
    let _ = FsError::Io;
    Ok(())
}

#[test]
fn the_copy_conflict_fixture_is_what_15d_draws() -> TestResult {
    let c = crate::fixtures::copy_conflict()?;
    let view = c.jobs.view(c.now, UtcOffset::UTC)?;
    let row = view.rows.first().ok_or("no running job")?;
    assert!(
        row.progress
            .label
            .as_str()
            .starts_with("Copying 49 items to Lisbon")
    );
    let ask = row.ask.as_ref().ok_or("no question")?;
    assert_eq!(ask.conflict.title().as_str(), "IMG_4821.HEIC differs");
    assert_eq!(ask.conflict.existing().heading.as_str(), "In Lisbon");
    assert_eq!(ask.conflict.incoming().heading.as_str(), "From KINGSTON");
    assert!(
        ask.conflict
            .existing()
            .detail
            .as_str()
            .starts_with("3.1 MB")
    );
    assert_eq!(
        ask.identical.as_ref().ok_or("identical")?.as_str(),
        "2 are identical byte for byte: they are skipped"
    );
    let recent = view.recent.as_ref().ok_or("nothing to undo")?;
    assert_eq!(recent.toast.text.as_str(), "Moved 12 items to Trash");
    assert_eq!(recent.age.as_str(), "2 min ago");
    assert!(matches!(
        view.ring.ok_or("ring")?.state,
        alder_view::ProgressState::Attention(_)
    ));
    // The copy went on past the question: some of the others have arrived.
    let arrived = c.fs.list(&p("/home/test/Pictures/2026/Lisbon"))?.len();
    assert!(arrived > 3 && arrived < 49, "{arrived}");
    Ok(())
}

#[test]
fn the_keys_ask_the_live_selection_and_shift_delete_is_its_own_chord() -> TestResult {
    use crate::controls::Controls;
    use alder_command::{Chord, CommandId};
    let (state, _) = crate::fixtures::home()?;
    let crate::WindowView::Browser(view) = crate::view(&state)? else {
        return Err("a browser".into());
    };
    let controls = Controls::new(&state, &view)?;
    let intent = |id: &str| controls.intent(&state, &CommandId::new(id).expect("an id"));
    let pictures = p("/home/test/Pictures");
    assert_eq!(intent("copy"), Some(Intent::Copy(vec![pictures.clone()])));
    assert_eq!(intent("cut"), Some(Intent::Cut(vec![pictures.clone()])));
    assert_eq!(intent("rename"), Some(Intent::Rename(pictures.clone())));
    assert_eq!(intent("trash"), Some(Intent::Trash(vec![pictures.clone()])));
    assert_eq!(intent("delete"), Some(Intent::Delete(vec![pictures])));
    assert_eq!(intent("paste"), Some(Intent::Paste));
    // Nothing selected: nothing to copy, but paste still applies.
    let (cleared, _) = crate::step(state.clone(), crate::Event::Select(Vec::new()));
    let controls = Controls::new(&cleared, &view)?;
    assert_eq!(controls.intent(&cleared, &CommandId::new("copy")?), None);
    assert_eq!(
        controls.intent(&cleared, &CommandId::new("paste")?),
        Some(Intent::Paste)
    );
    // Delete and Shift+Delete are different keys for different things.
    let id = |chord: &str, listing: bool| {
        controls
            .resolve(&Chord::parse(chord).expect("chord"), listing)
            .map(|c| c.as_str().to_owned())
    };
    assert_eq!(id("Delete", true).as_deref(), Some("trash"));
    assert_eq!(id("Shift+Delete", true).as_deref(), Some("delete"));
    assert_eq!(id("Ctrl+V", false).as_deref(), Some("paste"));
    assert_eq!(id("Ctrl+C", false), None);
    Ok(())
}
