use crate::restore::{Command, Ending, Event, Restore, Scan, Step, step};
use crate::restore_view::{Body, Context, Pill, view};
use alder_backup::{
    Answer, BackupError, BackupId, Counts, Failure, Found, GroveState, Job, Phase, Progress,
    RestoreOutcome, RestorePreview, Status,
};
use alder_domain::{Timestamp, UtcOffset};
use alder_fileops::{Mtime, Name, Size};

fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}
fn counts(files: u64, bytes: u64) -> Counts {
    Counts {
        files,
        bytes: Size::new(bytes),
    }
}
fn found(id: u64, computer: &str, groves: &[&str]) -> Found {
    Found {
        id: BackupId::new(id),
        computer: name(computer),
        at: Mtime::new(1_000_000_000_000),
        size: Size::new(31_400_000_000),
        groves: groves.iter().map(|g| name(g)).collect(),
    }
}
fn ctx() -> Context {
    Context {
        now: Timestamp::from_millis(1_000_000_000_000 + 30 * 60 * 60 * 1000),
        offset: UtcOffset::UTC,
    }
}
fn preview(differs: u64) -> RestorePreview {
    RestorePreview {
        new: counts(41_902, 1),
        identical: counts(6_300, 1),
        differs: counts(differs, 1),
        rebuilt: vec![name("rust"), name("node")],
        name_taken: vec![name("data")],
    }
}
fn run(events: Vec<Event>) -> (Restore, Vec<Command>) {
    let mut s = Restore::default();
    let mut last = Vec::new();
    for e in events {
        let (n, c) = step(s, e);
        s = n;
        last = c;
    }
    (s, last)
}
fn two_backups() -> Event {
    Event::Scanned(Scan {
        drives: 1,
        found: vec![
            found(1, "Rowan's laptop", &["rust", "node", "data"]),
            found(2, "Old desktop", &["rust"]),
        ],
    })
}

#[test]
fn opening_looks_at_the_drives() {
    let (s, commands) = run(vec![Event::Opened]);
    assert_eq!(commands, vec![Command::Scan, Command::CheckRunning]);
    assert!(s.scan.is_none() && s.step == Step::Choose);
}

#[test]
fn with_no_drive_the_first_step_says_so_and_waits() {
    let (s, _) = run(vec![Event::Opened, Event::Scanned(Scan::default())]);
    let v = view(&s, ctx());
    let Body::Choose { empty, rows, .. } = v.body else {
        panic!("step 1")
    };
    assert!(empty.unwrap().as_str().contains("Connect the drive"));
    assert!(rows.is_empty());
    assert!(!v.primary.unwrap().enabled);
}

#[test]
fn connecting_a_drive_looks_again_without_a_restart() {
    let (s, _) = run(vec![Event::Opened, Event::Scanned(Scan::default())]);
    let (s, commands) = step(s, Event::DrivesChanged);
    assert_eq!(commands, vec![Command::Scan]);
    assert!(s.scan.is_none());
    let (s, _) = step(s, two_backups());
    assert_eq!(s.scan.as_ref().unwrap().found.len(), 2);
}

#[test]
fn a_drive_with_no_backup_says_so() {
    let (s, _) = run(vec![
        Event::Opened,
        Event::Scanned(Scan {
            drives: 1,
            found: vec![],
        }),
    ]);
    let Body::Choose { empty, .. } = view(&s, ctx()).body else {
        panic!()
    };
    assert!(empty.unwrap().as_str().contains("no Alder backup"));
}

#[test]
fn one_backup_is_picked_and_two_wait_for_a_pick() {
    let (one, _) = run(vec![
        Event::Opened,
        Event::Scanned(Scan {
            drives: 1,
            found: vec![found(1, "Rowan's laptop", &[])],
        }),
    ]);
    assert_eq!(one.selected, Some(BackupId::new(1)));
    let (two, _) = run(vec![Event::Opened, two_backups()]);
    assert_eq!(two.selected, None);
    assert!(!view(&two, ctx()).primary.unwrap().enabled);
    let (two, _) = step(two, Event::Selected(BackupId::new(2)));
    assert!(view(&two, ctx()).primary.unwrap().enabled);
}

#[test]
fn a_backup_row_names_the_computer_the_time_the_size_and_the_groves() {
    let (s, _) = run(vec![Event::Opened, two_backups()]);
    let Body::Choose { rows, .. } = view(&s, ctx()).body else {
        panic!()
    };
    assert_eq!(rows[0].title.as_str(), "Rowan's laptop");
    assert_eq!(
        rows[0].line.as_str(),
        "Yesterday, 01:46 · 31.4 GB · 3 groves"
    );
    assert!(rows[1].line.as_str().ends_with("1 grove"));
}

#[test]
fn next_asks_for_the_preview_and_an_unreadable_backup_stays_on_step_one() {
    let (s, commands) = run(vec![
        Event::Opened,
        two_backups(),
        Event::Selected(BackupId::new(1)),
        Event::NextPressed,
    ]);
    assert_eq!(commands, vec![Command::Preview(BackupId::new(1))]);
    let (s, _) = step(
        s,
        Event::Previewed(
            BackupId::new(1),
            Err(BackupError::NotReadable(alder_fileops::Path::root())),
        ),
    );
    assert_eq!(s.step, Step::Choose);
    let Body::Choose { problem, .. } = view(&s, ctx()).body else {
        panic!()
    };
    assert!(problem.unwrap().as_str().contains("another account"));
}

fn at_review(differs: u64) -> Restore {
    run(vec![
        Event::Opened,
        two_backups(),
        Event::Selected(BackupId::new(1)),
        Event::NextPressed,
        Event::Previewed(BackupId::new(1), Ok(preview(differs))),
    ])
    .0
}

#[test]
fn restore_waits_for_the_answer_when_files_differ() {
    let s = at_review(8);
    assert_eq!(s.step, Step::Review);
    assert!(!s.can_restore());
    let v = view(&s, ctx());
    assert!(!v.primary.clone().unwrap().enabled);
    assert_eq!(v.hint.as_str(), "Choose one to go on.");
    // Pressing it anyway starts nothing.
    let (s, commands) = step(s, Event::RestorePressed);
    assert!(commands.is_empty() && s.step == Step::Review);
    // Neither answer is preselected.
    let Body::Review { question, .. } = v.body else {
        panic!()
    };
    let (_, options) = question.unwrap();
    assert!(options.iter().all(|o| !o.chosen));
}

#[test]
fn an_answer_enables_restore_and_the_command_carries_that_choice() {
    for answer in [Answer::KeepMine, Answer::UseBackup] {
        let (s, _) = step(at_review(8), Event::Answered(answer));
        assert!(s.can_restore());
        let (s, commands) = step(s, Event::RestorePressed);
        assert_eq!(s.step, Step::Running);
        let [Command::Start(id, Some(choice))] = commands.as_slice() else {
            panic!("{commands:?}")
        };
        assert_eq!(*id, BackupId::new(1));
        assert_eq!(choice.answer(), answer);
    }
}

#[test]
fn with_nothing_different_there_is_no_question_and_restore_is_ready() {
    let s = at_review(0);
    assert!(s.can_restore());
    let Body::Review {
        question, counts, ..
    } = view(&s, ctx()).body
    else {
        panic!()
    };
    assert!(question.is_none());
    assert_eq!(counts[0].number.as_str(), "41,902");
    let (_, commands) = step(s, Event::RestorePressed);
    assert_eq!(commands, vec![Command::Start(BackupId::new(1), None)]);
}

#[test]
fn step_two_says_which_groves_are_rebuilt_and_which_are_left() {
    let Body::Review {
        groves, heading, ..
    } = view(&at_review(8), ctx()).body
    else {
        panic!()
    };
    assert!(heading.as_str().starts_with("Rowan's laptop, Yesterday"));
    assert_eq!(groves[0].name.as_str(), "rust, node");
    assert_eq!(groves[1].name.as_str(), "data");
    assert!(
        groves[1]
            .note
            .as_ref()
            .unwrap()
            .as_str()
            .contains("already here")
    );
}

fn running() -> Restore {
    let (s, _) = step(at_review(0), Event::RestorePressed);
    step(s, Event::Started(Ok(()))).0
}

#[test]
fn progress_is_shown_for_the_files_and_then_for_each_grove() {
    let s = running();
    let (s, _) = step(
        s,
        Event::StatusChanged(Status::Running(
            Job::Restoring,
            Progress {
                phase: Phase::Restoring,
                done: counts(21_600, 14_200_000_000),
                expected: Some(counts(41_902, 27_300_000_000)),
            },
        )),
    );
    let Body::Running {
        bar,
        detail,
        groves,
        ..
    } = view(&s, ctx()).body
    else {
        panic!()
    };
    assert_eq!(bar.unwrap().get(), 515);
    assert_eq!(detail.as_str(), "21,600 of 41,902 files · 14.2 of 27.3 GB");
    assert_eq!(groves[0].pill.as_ref().unwrap().0, Pill::Quiet);
    let (s, _) = step(
        s,
        Event::StatusChanged(Status::Running(
            Job::Restoring,
            Progress {
                phase: Phase::Rebuilding,
                done: counts(41_902, 1),
                expected: Some(counts(41_902, 1)),
            },
        )),
    );
    let Body::Running { groves, .. } = view(&s, ctx()).body else {
        panic!()
    };
    assert_eq!(groves[0].pill.as_ref().unwrap().0, Pill::Busy);
}

#[test]
fn a_refused_start_goes_back_with_the_reason() {
    let (s, _) = step(at_review(0), Event::RestorePressed);
    let (s, _) = step(s, Event::Started(Err(BackupError::AlreadyRunning)));
    assert_eq!(s.step, Step::Review);
    let Body::Review { problem, .. } = view(&s, ctx()).body else {
        panic!()
    };
    assert!(problem.is_some());
}

#[test]
fn an_old_result_from_before_the_start_is_not_taken_for_this_one() {
    let (s, _) = step(at_review(0), Event::RestorePressed);
    let (s, _) = step(
        s,
        Event::StatusChanged(Status::Restored(RestoreOutcome::default())),
    );
    assert_eq!(s.step, Step::Running);
}

#[test]
fn the_result_names_what_was_restored_kept_and_each_grove() {
    let outcome = RestoreOutcome {
        added: counts(41_902, 1),
        kept: counts(8, 1),
        replaced: counts(0, 0),
        groves: vec![
            (name("rust"), GroveState::Running),
            (name("node"), GroveState::Failed("Could not be created: the image could not be downloaded. Restore again when you are online.".into())),
            (name("data"), GroveState::Skipped),
        ],
    };
    let (s, _) = step(running(), Event::StatusChanged(Status::Restored(outcome)));
    assert_eq!(s.step, Step::Done);
    let Body::Done {
        ok, line, groves, ..
    } = view(&s, ctx()).body
    else {
        panic!()
    };
    assert!(ok);
    assert_eq!(
        line.as_str(),
        "41,902 files restored. 8 files kept as they were on this computer."
    );
    assert_eq!(groves[0].pill.as_ref().unwrap().0, Pill::Good);
    assert_eq!(groves[1].pill.as_ref().unwrap().0, Pill::Bad);
    assert!(
        groves[1]
            .note
            .as_ref()
            .unwrap()
            .as_str()
            .contains("Restore again")
    );
    assert_eq!(groves[2].pill.as_ref().unwrap().1.as_str(), "Skipped");
    let (_, commands) = step(s, Event::DonePressed);
    assert_eq!(commands, vec![Command::Close]);
}

#[test]
fn a_failed_restore_says_how_far_it_got() {
    let (s, _) = step(
        running(),
        Event::StatusChanged(Status::Failed {
            job: Job::Restoring,
            reason: Failure::LocationRemoved,
            progress: Some(Progress {
                phase: Phase::Restoring,
                done: counts(120, 1),
                expected: None,
            }),
        }),
    );
    assert!(matches!(
        s.ending,
        Some(Ending::Failed(Failure::LocationRemoved, _))
    ));
    let Body::Done { ok, line, .. } = view(&s, ctx()).body else {
        panic!()
    };
    assert!(!ok);
    assert!(
        line.as_str()
            .contains("120 files restored before it stopped")
    );
}

#[test]
fn cancel_stops_a_running_restore_and_closes_otherwise() {
    assert_eq!(
        step(running(), Event::CancelPressed).1,
        vec![Command::CancelJob]
    );
    assert_eq!(
        step(at_review(0), Event::CancelPressed).1,
        vec![Command::Close]
    );
    assert_eq!(
        step(Restore::default(), Event::CancelPressed).1,
        vec![Command::Close]
    );
}

#[test]
fn back_returns_to_step_one_and_forgets_the_answer() {
    let (s, _) = step(at_review(8), Event::Answered(Answer::UseBackup));
    let (s, _) = step(s, Event::BackPressed);
    assert_eq!(s.step, Step::Choose);
    assert!(s.answer.is_none() && s.preview.is_none());
}

fn restoring(done: u64) -> Status {
    Status::Running(
        Job::Restoring,
        Progress {
            phase: Phase::Restoring,
            done: counts(done, 1),
            expected: Some(counts(100, 1)),
        },
    )
}

#[test]
fn a_restore_already_running_is_followed_when_the_dialog_opens() {
    let (s, _) = run(vec![Event::Opened, Event::Attached(restoring(40))]);
    assert_eq!(s.step, Step::Running);
    assert!(s.started);
    // And its result is shown when it ends.
    let (s, _) = step(
        s,
        Event::StatusChanged(Status::Restored(RestoreOutcome::default())),
    );
    assert_eq!(s.step, Step::Done);
}

#[test]
fn a_backup_running_or_a_restore_seen_after_the_person_moved_on_is_not_attached() {
    let backing_up = Status::Running(
        Job::BackingUp,
        Progress {
            phase: Phase::Copying,
            done: counts(1, 1),
            expected: None,
        },
    );
    let (s, _) = run(vec![Event::Opened, Event::Attached(backing_up)]);
    assert_eq!(s.step, Step::Choose);
    let (s, _) = step(at_review(0), Event::Attached(restoring(1)));
    assert_eq!(s.step, Step::Review);
}

#[test]
fn a_failed_grove_offers_groves_and_the_press_opens_it() {
    let outcome = RestoreOutcome {
        groves: vec![
            (name("rust"), GroveState::Running),
            (name("node"), GroveState::Failed("no".into())),
        ],
        ..RestoreOutcome::default()
    };
    let (s, _) = step(running(), Event::StatusChanged(Status::Restored(outcome)));
    let Body::Done { open_groves, .. } = view(&s, ctx()).body else {
        panic!()
    };
    assert!(open_groves);
    let (_, commands) = step(s, Event::OpenGrovesPressed);
    assert_eq!(commands, vec![Command::OpenGroves]);
    // All well: no button.
    let all_well = RestoreOutcome {
        groves: vec![(name("rust"), GroveState::Running)],
        ..RestoreOutcome::default()
    };
    let (s, _) = step(running(), Event::StatusChanged(Status::Restored(all_well)));
    let Body::Done { open_groves, .. } = view(&s, ctx()).body else {
        panic!()
    };
    assert!(!open_groves);
}
