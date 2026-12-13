//! The restore dialog as words: what each step says, from [`Restore`].

use crate::restore::{Ending, Restore, Step, grove_words};
use alder_backup::{Answer, BackupError, Failure, GroveState, Phase, Progress};
use alder_domain::quantity::{day_and_time, size, size_of};
use alder_domain::{Bytes, Timestamp, UtcOffset};
use alder_view::{Permille, Text};

/// What the words depend on besides the state: when it is, and where.
#[derive(Clone, Copy, Debug)]
pub struct Context {
    /// Now.
    pub now: Timestamp,
    /// The viewer's offset from UTC.
    pub offset: UtcOffset,
}

/// A backup in step 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupRow {
    /// The backup.
    pub id: alder_backup::BackupId,
    /// The computer's name.
    pub title: Text,
    /// When, how big, how many groves.
    pub line: Text,
    /// Picked.
    pub selected: bool,
}

/// A number and what it counts, in step 2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Count {
    /// The number as written ("41,902").
    pub number: Text,
    /// The rest of the sentence.
    pub words: Text,
    /// This is the one that needs the person's attention.
    pub attention: bool,
}

/// One answer to the question in step 2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Option_ {
    /// Which answer it gives.
    pub answer: Answer,
    /// Its title.
    pub title: Text,
    /// Its line.
    pub line: Text,
    /// Chosen. Neither is at first.
    pub chosen: bool,
}

/// How a grove stands, as a colour of pill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pill {
    /// Done and running.
    Good,
    /// Being made.
    Busy,
    /// Waiting its turn, or left as it was.
    Quiet,
    /// It did not work.
    Bad,
}

/// A grove in a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroveLine {
    /// Its name.
    pub name: Text,
    /// Words under it, when there are some.
    pub note: Option<Text>,
    /// The pill at the right.
    pub pill: Option<(Pill, Text)>,
}

/// What a step shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// Step 1.
    Choose {
        /// "Backups on the drive".
        heading: Text,
        /// Why there is no list: no drive, or none with a backup.
        empty: Option<Text>,
        /// The backups.
        rows: Vec<BackupRow>,
        /// A backup that could not be used.
        problem: Option<Text>,
    },
    /// Step 2.
    Review {
        /// The backup, by computer and time.
        heading: Text,
        /// Files that will be added, are here, differ.
        counts: Vec<Count>,
        /// The heading and answers of the one question, when some files differ.
        question: Option<(Text, Vec<Option_>)>,
        /// Groves that will be rebuilt or left.
        groves: Vec<GroveLine>,
        /// A refusal.
        problem: Option<Text>,
    },
    /// Step 3.
    Running {
        /// "Restoring your files".
        heading: Text,
        /// The bar, when the total is known.
        bar: Option<Permille>,
        /// "21,600 of 41,902 files".
        detail: Text,
        /// The groves and where each is.
        groves: Vec<GroveLine>,
    },
    /// Step 4.
    Done {
        /// Whether it worked.
        ok: bool,
        /// "Your files are back".
        heading: Text,
        /// What was restored and kept.
        line: Text,
        /// Each grove.
        groves: Vec<GroveLine>,
        /// Whether a grove failed, so the result offers Groves, where it can be tried again.
        open_groves: bool,
    },
}

/// The primary button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Primary {
    /// Its words.
    pub text: Text,
    /// Whether it can be pressed.
    pub enabled: bool,
}

/// The whole dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    /// The dialog's title.
    pub title: Text,
    /// "1 of 4".
    pub step_of: Text,
    /// What the step shows.
    pub body: Body,
    /// The words at the foot's left.
    pub hint: Text,
    /// The secondary button, when there is one.
    pub cancel: Option<Text>,
    /// The primary button.
    pub primary: Option<Primary>,
}

/// A number with thousands separators.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && digits.len().saturating_sub(i).checked_rem(3) == Some(0) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn files(n: u64) -> String {
    if n == 1 {
        "1 file".to_owned()
    } else {
        format!("{} files", grouped(n))
    }
}

fn groves(n: usize) -> String {
    if n == 1 {
        "1 grove".to_owned()
    } else {
        format!("{n} groves")
    }
}

fn stamp(millis: u64, ctx: Context) -> String {
    day_and_time(ctx.now, Timestamp::from_millis(millis), ctx.offset).to_string()
}

fn problem_words(e: &BackupError) -> String {
    match e {
        BackupError::NotReadable(_) => "Alder can't read some of the files in this backup. They belong to another account on this drive. Open the drive as that account, or change who owns the Alder Backup folder.".to_owned(),
        BackupError::NotConnected => "The drive is not connected.".to_owned(),
        BackupError::NoSuchBackup(_) => "That backup is no longer there.".to_owned(),
        BackupError::AlreadyRunning => "Another backup or restore is running.".to_owned(),
        BackupError::ChoiceRequired => "Choose what happens to the files that differ.".to_owned(),
        BackupError::NoLocation
        | BackupError::NotRunning
        | BackupError::Unsuitable(_)
        | BackupError::Failed(_)
        | BackupError::SettingsManaged
        | BackupError::SettingsUnwritable
        | BackupError::Unavailable => {
            "The backup service did not answer. Try again in a moment.".to_owned()
        }
    }
}

fn failure_words(f: Failure) -> &'static str {
    match f {
        Failure::LocationRemoved => "The drive was disconnected.",
        Failure::LocationFull => "The drive is full.",
        Failure::HomeFull => "There is not enough room in your Home.",
        Failure::Cancelled => "The restore was cancelled.",
        Failure::NotReadable => "Some files in the backup could not be read.",
        Failure::Io => "Something went wrong while copying.",
    }
}

fn choose_body(s: &Restore, ctx: Context) -> Body {
    let (empty, rows) = match &s.scan {
        None => (Some("Looking for backups".to_owned()), Vec::new()),
        Some(scan) if scan.drives == 0 => (
            Some("Connect the drive that holds your backup. This waits for it.".to_owned()),
            Vec::new(),
        ),
        Some(scan) if scan.found.is_empty() => (
            Some("There is no Alder backup on the connected drive.".to_owned()),
            Vec::new(),
        ),
        Some(scan) => (
            None,
            scan.found
                .iter()
                .map(|f| BackupRow {
                    id: f.id,
                    title: Text::new(f.computer.as_str()),
                    line: Text::new(format!(
                        "{} · {} · {}",
                        stamp(f.at.millis(), ctx),
                        size(Bytes(f.size.bytes())),
                        groves(f.groves.len())
                    )),
                    selected: s.selected == Some(f.id),
                })
                .collect(),
        ),
    };
    Body::Choose {
        heading: Text::new("Backups on your drive"),
        empty: empty.map(Text::new),
        rows,
        problem: s.problem.as_ref().map(|e| Text::new(problem_words(e))),
    }
}

fn review_body(s: &Restore, ctx: Context) -> Body {
    let preview = s.preview.clone().unwrap_or_default();
    let heading = s.chosen().map_or_else(String::new, |f| {
        format!("{}, {}", f.computer.as_str(), stamp(f.at.millis(), ctx))
    });
    let n_diff = preview.differs.files;
    let mut counts = vec![
        Count {
            number: Text::new(grouped(preview.new.files)),
            words: Text::new(if preview.new.files == 1 {
                "file will be added.".to_owned()
            } else {
                "files will be added.".to_owned()
            }),
            attention: false,
        },
        Count {
            number: Text::new(grouped(preview.identical.files)),
            words: Text::new("are already here."),
            attention: false,
        },
    ];
    if n_diff > 0 {
        counts.push(Count {
            number: Text::new(grouped(n_diff)),
            words: Text::new("are different on this computer."),
            attention: true,
        });
    }
    let question = (n_diff > 0).then(|| {
        let many = if n_diff == 1 {
            "that file".to_owned()
        } else {
            format!("those {}", grouped(n_diff))
        };
        (
            Text::new(format!("For the {} that differ", grouped(n_diff))),
            vec![
                Option_ {
                    answer: Answer::KeepMine,
                    title: Text::new("Keep the files on this computer"),
                    line: Text::new(format!("The backup's version of {many} is not restored.")),
                    chosen: s.answer == Some(Answer::KeepMine),
                },
                Option_ {
                    answer: Answer::UseBackup,
                    title: Text::new("Use the backup's files"),
                    line: Text::new(format!(
                        "The {} here {} moved to the Trash first.",
                        files(n_diff),
                        if n_diff == 1 { "is" } else { "are" }
                    )),
                    chosen: s.answer == Some(Answer::UseBackup),
                },
            ],
        )
    });
    let mut lines = Vec::new();
    if !preview.rebuilt.is_empty() {
        let names: Vec<&str> = preview.rebuilt.iter().map(|n| n.as_str()).collect();
        lines.push(GroveLine {
            name: Text::new(names.join(", ")),
            note: None,
            pill: Some((Pill::Quiet, Text::new("From their images"))),
        });
    }
    for n in &preview.name_taken {
        lines.push(GroveLine {
            name: Text::new(n.as_str()),
            note: Some(Text::new(
                "A grove with this name is already here, so it is left as it is.",
            )),
            pill: None,
        });
    }
    Body::Review {
        heading: Text::new(heading),
        counts,
        question,
        groves: lines,
        problem: s.problem.as_ref().map(|e| Text::new(problem_words(e))),
    }
}

fn running_body(s: &Restore) -> Body {
    let progress: Option<Progress> = s.progress;
    let (heading, bar, detail) = match progress {
        Some(p) => {
            let (heading, expected) = match p.phase {
                Phase::Rebuilding => ("Rebuilding your groves", p.expected),
                Phase::Scanning | Phase::Copying | Phase::Finishing | Phase::Restoring => {
                    ("Restoring your files", p.expected)
                }
            };
            match expected {
                Some(total) if total.files > 0 => {
                    let part = u128::from(p.done.files.min(total.files))
                        .saturating_mul(1000)
                        .checked_div(u128::from(total.files))
                        .unwrap_or(0);
                    let permille = u16::try_from(part).ok().and_then(|v| Permille::new(v).ok());
                    let used = Bytes(p.done.bytes.bytes());
                    let all = Bytes(total.bytes.bytes());
                    (
                        heading,
                        permille,
                        format!(
                            "{} of {} files · {}",
                            grouped(p.done.files),
                            grouped(total.files),
                            size_of(used, all)
                        ),
                    )
                }
                _ => (heading, None, "Counting the files".to_owned()),
            }
        }
        None => ("Restoring your files", None, "Starting".to_owned()),
    };
    let rebuilding = progress.is_some_and(|p| p.phase == Phase::Rebuilding);
    let names: Vec<GroveLine> = s
        .preview
        .as_ref()
        .map(|p| {
            p.rebuilt
                .iter()
                .map(|n| GroveLine {
                    name: Text::new(n.as_str()),
                    note: None,
                    pill: Some(if rebuilding {
                        (Pill::Busy, Text::new("Creating"))
                    } else {
                        (Pill::Quiet, Text::new("Waiting"))
                    }),
                })
                .collect()
        })
        .unwrap_or_default();
    Body::Running {
        heading: Text::new(heading),
        bar,
        detail: Text::new(detail),
        groves: names,
    }
}

fn done_body(s: &Restore) -> Body {
    match &s.ending {
        Some(Ending::Restored(o)) => {
            let line = if o.kept.files == 0 && o.replaced.files == 0 {
                format!("{} restored.", files(o.added.files))
            } else if o.replaced.files == 0 {
                format!(
                    "{} restored. {} kept as {} on this computer.",
                    files(o.added.files),
                    files(o.kept.files),
                    if o.kept.files == 1 {
                        "it was"
                    } else {
                        "they were"
                    }
                )
            } else {
                format!(
                    "{} restored. {} replaced, the old ones are in the Trash. {} kept.",
                    files(o.added.files),
                    files(o.replaced.files),
                    files(o.kept.files)
                )
            };
            let lines = o
                .groves
                .iter()
                .map(|(name, state)| {
                    let (pill, text) = match state {
                        GroveState::Running => (Pill::Good, "Running"),
                        GroveState::Skipped => (Pill::Quiet, "Skipped"),
                        GroveState::Failed(_) => (Pill::Bad, "Failed"),
                    };
                    GroveLine {
                        name: Text::new(name.as_str()),
                        note: match state {
                            GroveState::Running => None,
                            GroveState::Skipped | GroveState::Failed(_) => {
                                Some(Text::new(grove_words(state)))
                            }
                        },
                        pill: Some((pill, Text::new(text))),
                    }
                })
                .collect();
            Body::Done {
                ok: true,
                heading: Text::new("Your files are back"),
                line: Text::new(line),
                open_groves: o
                    .groves
                    .iter()
                    .any(|(_, state)| matches!(state, GroveState::Failed(_))),
                groves: lines,
            }
        }
        Some(Ending::Failed(reason, progress)) => {
            let done = progress.map_or(0, |p| p.done.files);
            Body::Done {
                ok: false,
                heading: Text::new("The restore did not finish"),
                line: Text::new(format!(
                    "{} {} restored before it stopped. Nothing was removed.",
                    failure_words(*reason),
                    files(done)
                )),
                groves: Vec::new(),
                open_groves: false,
            }
        }
        None => Body::Done {
            ok: false,
            heading: Text::new("The restore did not finish"),
            line: Text::new(String::new()),
            groves: Vec::new(),
            open_groves: false,
        },
    }
}

/// The dialog for a state.
pub fn view(s: &Restore, ctx: Context) -> View {
    match s.step {
        Step::Choose => View {
            title: Text::new("Restore from a backup"),
            step_of: Text::new("1 of 4"),
            body: choose_body(s, ctx),
            hint: Text::new("Your files are not changed yet."),
            cancel: Some(Text::new("Cancel")),
            primary: Some(Primary {
                text: Text::new("Next"),
                enabled: s.selected.is_some(),
            }),
        },
        Step::Review => View {
            title: Text::new("What will happen"),
            step_of: Text::new("2 of 4"),
            body: review_body(s, ctx),
            hint: Text::new(if s.can_restore() {
                "Nothing is removed."
            } else {
                "Choose one to go on."
            }),
            cancel: Some(Text::new("Cancel")),
            primary: Some(Primary {
                text: Text::new("Restore"),
                enabled: s.can_restore(),
            }),
        },
        Step::Running => View {
            title: Text::new("Restoring"),
            step_of: Text::new("3 of 4"),
            body: running_body(s),
            hint: Text::new("Nothing here is replaced."),
            cancel: Some(Text::new("Cancel")),
            primary: None,
        },
        Step::Done => View {
            title: Text::new("Restored"),
            step_of: Text::new("4 of 4"),
            body: done_body(s),
            hint: Text::new(""),
            cancel: None,
            primary: Some(Primary {
                text: Text::new("Done"),
                enabled: true,
            }),
        },
    }
}
