//! Named states for screenshots and tests: `--fixture <name>` with the app's `fixture` feature.

use crate::{AppKey, State, Status, Why};

/// The `os-release` a fixture window shows, whatever machine it runs on.
pub const OS_RELEASE: &str = "PRETTY_NAME=\"Alder Linux 26.12 (development)\"\nVERSION_ID=26.12\n";

/// The state a fixture names.
pub fn named(name: &str) -> Option<State> {
    let apps = |t, v, c| {
        vec![
            (AppKey::Terminal, t),
            (AppKey::VsCode, v),
            (AppKey::Chrome, c),
        ]
    };
    let base = State::default();
    Some(match name {
        "installing" => State {
            apps: apps(
                Status::Ready,
                Status::Ready,
                Status::Installing {
                    done: 148_000_000,
                    total: 231_000_000,
                },
            ),
            ..base
        },
        "ready" => State {
            apps: apps(Status::Ready, Status::Ready, Status::Ready),
            ..base
        },
        "offline" => State {
            apps: apps(
                Status::Ready,
                Status::Waiting(Why::NoNetwork),
                Status::Waiting(Why::NoNetwork),
            ),
            ..base
        },
        _ => return None,
    })
}

/// A restore dialog at a named step, for screenshots: `choose`, `choose-none`, `review`,
/// `running`, `done`.
pub fn restore_named(name: &str) -> Option<crate::restore::Restore> {
    use crate::restore::{Ending, Restore, Scan, Step};
    use alder_backup::{
        BackupId, Counts, Found, GroveState, Phase, Progress, RestoreOutcome, RestorePreview,
    };
    use alder_fileops::{Mtime, Name, Size};
    let n = |s: &str| Name::new(s).ok();
    let counts = |files: u64, bytes: u64| Counts {
        files,
        bytes: Size::new(bytes),
    };
    // A fixed moment, so a screenshot is the same every time.
    let at = Mtime::new(1_797_000_000_000);
    let found = |id: u64, computer: &str, bytes: u64, groves: &[&str]| -> Option<Found> {
        Some(Found {
            id: BackupId::new(id),
            computer: n(computer)?,
            at,
            size: Size::new(bytes),
            groves: groves.iter().filter_map(|g| n(g)).collect(),
        })
    };
    let two = Scan {
        drives: 1,
        found: vec![
            found(
                1,
                "Rowan's laptop",
                31_400_000_000,
                &["rust", "node", "data"],
            )?,
            found(2, "Old desktop", 18_900_000_000, &["rust"])?,
        ],
    };
    let preview = RestorePreview {
        new: counts(41_902, 27_300_000_000),
        identical: counts(6_300, 1),
        differs: counts(8, 1),
        rebuilt: vec![n("rust")?, n("node")?],
        name_taken: vec![n("data")?],
    };
    let base = Restore {
        scan: Some(two),
        selected: Some(BackupId::new(1)),
        ..Restore::default()
    };
    Some(match name {
        "choose" => base,
        "choose-none" => Restore {
            scan: Some(Scan::default()),
            selected: None,
            ..base
        },
        "review" => Restore {
            step: Step::Review,
            preview: Some(preview),
            ..base
        },
        "running" => Restore {
            step: Step::Running,
            started: true,
            preview: Some(preview),
            progress: Some(Progress {
                phase: Phase::Restoring,
                done: counts(21_600, 14_200_000_000),
                expected: Some(counts(41_902, 27_300_000_000)),
            }),
            ..base
        },
        "done" => Restore {
            step: Step::Done,
            started: true,
            preview: Some(preview),
            ending: Some(Ending::Restored(RestoreOutcome {
                added: counts(41_902, 27_300_000_000),
                kept: counts(8, 1),
                replaced: counts(0, 0),
                groves: vec![
                    (n("rust")?, GroveState::Running),
                    (
                        n("node")?,
                        GroveState::Failed(
                            "Could not be created: the image could not be downloaded. Restore again when you are online."
                                .to_owned(),
                        ),
                    ),
                    (n("data")?, GroveState::Skipped),
                ],
            })),
            ..base
        },
        _ => return None,
    })
}
