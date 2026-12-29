//! First reading: static loading layout (`14p`) and five-second timed failure (#1098).
//!
//! A sans-IO machine over controlled monotonic [`Millis`]. Distinguishes live
//! startup (`Loading`) from `--fixture empty` and from a loaded quiet machine.

use alder_domain::{
    Form, Millis,
    quantity::{self, DurationText},
};
use alder_view::{
    Action, ActionId, AppIconName, Brand, EmptyState, IconName, Label, Lead, Row, RowId, Section,
    Sidebar, Text, Trailing, ViewError,
};

/// The one-second design goal for showing the first reading.
pub const GOAL: Millis = Millis(1_000);

/// A first reading that takes at least five seconds becomes the failed state.
pub const DEADLINE: Millis = Millis(5_000);

/// Why the first reading did not produce data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureReason {
    /// No reading completed within [`DEADLINE`].
    TimedOut,
    /// The worker failed to read system sources.
    ReadError,
}

/// Lifecycle phase of the window's first reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Waiting for the first sample: show static `fill-2` shapes, no spinner, no zeros.
    Loading {
        /// Monotonic attempt counter (starts at 1; increments on Retry).
        attempt: u64,
        /// Controlled timestamp when this attempt began.
        started: Millis,
    },
    /// First reading timed out or failed; offers Retry.
    ReadingFailed {
        /// Attempt that failed or timed out.
        attempt: u64,
        /// Why it failed.
        reason: FailureReason,
    },
    /// At least one reading succeeded.
    Ready {
        /// Elapsed time from the active attempt's start to first observation.
        first_sample: Millis,
    },
    /// The window closed; ignore any late completions or timers.
    Closed,
}

/// Inputs to [`FirstRead::step`]. All timestamps come from the caller's clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Controlled clock tick (used to enforce [`DEADLINE`]).
    Tick {
        /// Current monotonic time.
        now: Millis,
    },
    /// Worker completed a read attempt (`ok = true` carries a valid reading).
    Observed {
        /// Which attempt produced this result.
        attempt: u64,
        /// Current monotonic time.
        now: Millis,
        /// Whether the reading succeeded.
        ok: bool,
    },
    /// The user activated Retry from the failed state.
    Retry {
        /// Current monotonic time.
        now: Millis,
    },
    /// The window closed.
    WindowClosed,
}

/// Work requested of the app edge by [`FirstRead::step`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// No side effect needed.
    None,
    /// Begin sampling attempt `attempt` off the main thread and arm the 5 s deadline.
    StartAttempt(u64),
    /// Cancel any pending timers and drop worker results.
    Stop,
}

/// Pure state machine governing Monitor's first reading (#1098).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirstRead {
    phase: Phase,
    started: Millis,
}

impl FirstRead {
    /// Enter `Loading` for attempt 1 at controlled time `now`.
    #[must_use]
    pub fn start(now: Millis) -> (Self, Command) {
        (
            Self {
                phase: Phase::Loading {
                    attempt: 1,
                    started: now,
                },
                started: now,
            },
            Command::StartAttempt(1),
        )
    }

    /// Current phase.
    #[must_use]
    pub const fn phase(&self) -> Phase {
        self.phase
    }

    /// Elapsed time to the first reading if it exceeded the one-second design goal.
    #[must_use]
    pub const fn missed_goal(&self) -> Option<Millis> {
        match self.phase {
            Phase::Ready { first_sample } if first_sample.0 > GOAL.0 => Some(first_sample),
            Phase::Loading { .. }
            | Phase::ReadingFailed { .. }
            | Phase::Ready { .. }
            | Phase::Closed => None,
        }
    }

    /// Advance the state machine without touching any clock or I/O.
    pub fn step(&mut self, event: Event) -> Command {
        if self.phase == Phase::Closed {
            return Command::None;
        }
        if matches!(event, Event::WindowClosed) {
            self.phase = Phase::Closed;
            return Command::Stop;
        }
        match (self.phase, event) {
            (
                Phase::Loading {
                    attempt: cur,
                    started,
                },
                Event::Tick { now },
            ) => {
                if now.0.saturating_sub(started.0) >= DEADLINE.0 {
                    self.phase = Phase::ReadingFailed {
                        attempt: cur,
                        reason: FailureReason::TimedOut,
                    };
                }
                Command::None
            }
            (
                Phase::Loading {
                    attempt: cur,
                    started,
                },
                Event::Observed { attempt, now, ok },
            ) => {
                if ok {
                    self.phase = Phase::Ready {
                        first_sample: Millis(now.0.saturating_sub(started.0)),
                    };
                } else if attempt == cur {
                    self.phase = Phase::ReadingFailed {
                        attempt: cur,
                        reason: FailureReason::ReadError,
                    };
                }
                Command::None
            }
            (Phase::ReadingFailed { .. }, Event::Observed { now, ok: true, .. }) => {
                // Late completion with valid data recovers immediately.
                self.phase = Phase::Ready {
                    first_sample: Millis(now.0.saturating_sub(self.started.0)),
                };
                Command::None
            }
            (Phase::ReadingFailed { attempt, .. }, Event::Retry { now }) => {
                let next = attempt.saturating_add(1);
                self.started = now;
                self.phase = Phase::Loading {
                    attempt: next,
                    started: now,
                };
                Command::StartAttempt(next)
            }
            (
                Phase::Loading { .. } | Phase::ReadingFailed { .. } | Phase::Ready { .. },
                Event::Tick { .. } | Event::Observed { .. } | Event::Retry { .. },
            )
            | (Phase::Closed, _)
            | (_, Event::WindowClosed) => Command::None,
        }
    }
}

/// Static placeholder model for `14p`: no spinner, no fabricated readings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadingView {
    /// Navigation rows with no figures yet.
    pub sidebar: Sidebar,
    /// `"Reading this computer…"`
    pub title: Text,
    /// Explanation beneath the headline.
    pub body: Text,
    /// Range toggle labels (`1 min`, `1 hour`, `1 day`).
    pub ranges: [DurationText; 3],
    /// Static metric card placeholder count.
    pub tiles: usize,
    /// Static row placeholders under "Using the most".
    pub consumer_rows: usize,
    /// Static row placeholders under "Groves".
    pub grove_rows: usize,
}

fn nav_row(id: &str, icon: &str, title: &str) -> Result<Row, ViewError> {
    Ok(Row {
        id: RowId::new(id)?,
        lead: Lead::Icon(IconName::new(icon)?),
        title: Text::new(title),
        subtitle: None,
        trailing: Trailing::None,
        label: Label::new(title)?,
        enabled: true,
    })
}

/// Navigation sidebar with no fabricated figures for loading and failed first reads.
///
/// # Errors
/// Returns [`ViewError`] if a static icon or row identifier is invalid.
pub fn empty_sidebar() -> Result<Sidebar, ViewError> {
    Sidebar::new(
        Label::new("Monitor")?,
        Some(Brand {
            app: AppIconName::new("dev.alderlinux.Monitor")?,
            title: Text::new("Monitor"),
        }),
        vec![
            Section {
                heading: None,
                rows: vec![
                    nav_row("overview", "gauge", "Overview")?,
                    nav_row("apps", "layout-grid", "Apps & groves")?,
                ],
            },
            Section {
                heading: Some(Text::new("Performance")),
                rows: vec![
                    nav_row("cpu", "cpu", "Processor")?,
                    nav_row("memory", "memory-stick", "Memory")?,
                    nav_row("disk", "hard-drive", "Storage")?,
                    nav_row("net", "network", "Network")?,
                ],
            },
            Section {
                heading: None,
                rows: vec![nav_row("startup", "rocket", "Startup apps")?],
            },
        ],
        Some(RowId::new("overview")?),
    )
}

/// The static loading layout of `14p-monitor-loading.png`.
///
/// # Errors
/// Returns [`ViewError`] if any static view identifier is invalid.
pub fn loading_view() -> Result<LoadingView, ViewError> {
    Ok(LoadingView {
        sidebar: empty_sidebar()?,
        title: Text::new("Reading this computer…"),
        body: Text::new(
            "Monitor has just opened. The first figures come in about a second; \
             charts fill in from the left.",
        ),
        ranges: [
            quantity::duration(Millis(60_000), Form::Compact),
            quantity::duration(Millis(3_600_000), Form::Prose),
            quantity::duration(Millis(86_400_000), Form::Compact),
        ],
        tiles: 4,
        consumer_rows: 4,
        grove_rows: 2,
    })
}

/// The timed or errored first-reading state with a Retry action.
///
/// # Errors
/// Returns [`ViewError`] if any static view identifier is invalid.
pub fn reading_failed_view(reason: FailureReason) -> Result<EmptyState, ViewError> {
    let body = match reason {
        FailureReason::TimedOut => {
            "Monitor did not get a first reading within five seconds. \
             Check that the system sources are responding, then try again."
        }
        FailureReason::ReadError => {
            "Monitor could not read this computer’s processor or memory counters. \
             Try again to read them now."
        }
    };
    Ok(EmptyState {
        icon: IconName::new("circle-alert")?,
        title: Text::new("Could not read this computer"),
        body: Some(Text::new(body)),
        actions: vec![
            Action::new(
                ActionId::new("retry")?,
                Text::new("Try again"),
                Label::new("Try again to read this computer")?,
            )
            .with_icon(IconName::new("refresh-cw")?),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_observation_succeeds_and_measures_against_the_one_second_goal() {
        let (mut state, cmd) = FirstRead::start(Millis(100));
        assert_eq!(cmd, Command::StartAttempt(1));
        assert_eq!(
            state.phase(),
            Phase::Loading {
                attempt: 1,
                started: Millis(100)
            }
        );
        assert_eq!(
            state.step(Event::Observed {
                attempt: 1,
                now: Millis(450),
                ok: true,
            }),
            Command::None
        );
        assert_eq!(
            state.phase(),
            Phase::Ready {
                first_sample: Millis(350)
            }
        );
        assert_eq!(state.missed_goal(), None);

        let (mut slow, _) = FirstRead::start(Millis(0));
        slow.step(Event::Observed {
            attempt: 1,
            now: Millis(1_400),
            ok: true,
        });
        assert_eq!(slow.missed_goal(), Some(Millis(1_400)));
    }

    #[test]
    fn five_second_deadline_moves_a_stalled_worker_to_failed_and_late_completion_recovers() {
        let (mut state, _) = FirstRead::start(Millis(1_000));
        assert_eq!(
            state.step(Event::Tick { now: Millis(5_999) }),
            Command::None
        );
        assert!(matches!(state.phase(), Phase::Loading { attempt: 1, .. }));
        assert_eq!(
            state.step(Event::Tick { now: Millis(6_000) }),
            Command::None
        );
        assert_eq!(
            state.phase(),
            Phase::ReadingFailed {
                attempt: 1,
                reason: FailureReason::TimedOut,
            }
        );
        // A late failure keeps the failed state; a late success immediately shows data.
        state.step(Event::Observed {
            attempt: 1,
            now: Millis(6_500),
            ok: false,
        });
        assert!(matches!(state.phase(), Phase::ReadingFailed { .. }));
        state.step(Event::Observed {
            attempt: 1,
            now: Millis(7_200),
            ok: true,
        });
        assert_eq!(
            state.phase(),
            Phase::Ready {
                first_sample: Millis(6_200)
            }
        );
        assert_eq!(state.missed_goal(), Some(Millis(6_200)));
    }

    #[test]
    fn immediate_failure_and_retry_ignore_stale_errors_from_earlier_attempts() {
        let (mut state, _) = FirstRead::start(Millis(0));
        state.step(Event::Observed {
            attempt: 1,
            now: Millis(200),
            ok: false,
        });
        assert_eq!(
            state.phase(),
            Phase::ReadingFailed {
                attempt: 1,
                reason: FailureReason::ReadError,
            }
        );
        assert_eq!(
            state.step(Event::Retry { now: Millis(300) }),
            Command::StartAttempt(2)
        );
        assert_eq!(
            state.phase(),
            Phase::Loading {
                attempt: 2,
                started: Millis(300)
            }
        );
        // Stale failure from attempt 1 must not abort attempt 2.
        state.step(Event::Observed {
            attempt: 1,
            now: Millis(500),
            ok: false,
        });
        assert!(matches!(state.phase(), Phase::Loading { attempt: 2, .. }));
        // Deadline is measured from retry start (300 + 5000 = 5300).
        state.step(Event::Tick { now: Millis(5_299) });
        assert!(matches!(state.phase(), Phase::Loading { attempt: 2, .. }));
        state.step(Event::Observed {
            attempt: 2,
            now: Millis(900),
            ok: true,
        });
        assert_eq!(
            state.phase(),
            Phase::Ready {
                first_sample: Millis(600)
            }
        );
    }

    #[test]
    fn window_close_stops_from_any_phase_and_ignores_late_events() {
        for phase in [0u8, 1, 2] {
            let (mut state, _) = FirstRead::start(Millis(0));
            if phase == 1 {
                state.step(Event::Tick { now: DEADLINE });
            } else if phase == 2 {
                state.step(Event::Observed {
                    attempt: 1,
                    now: Millis(100),
                    ok: true,
                });
            }
            assert_eq!(state.step(Event::WindowClosed), Command::Stop);
            assert_eq!(state.phase(), Phase::Closed);
            assert_eq!(
                state.step(Event::Tick { now: Millis(9_999) }),
                Command::None
            );
            assert_eq!(
                state.step(Event::Observed {
                    attempt: 1,
                    now: Millis(9_999),
                    ok: true,
                }),
                Command::None
            );
            assert_eq!(
                state.step(Event::Retry {
                    now: Millis(10_000)
                }),
                Command::None
            );
            assert_eq!(state.phase(), Phase::Closed);
        }
    }

    #[test]
    fn loading_and_failed_views_have_no_fabricated_readings_and_offer_retry() {
        let loading = loading_view().unwrap();
        assert_eq!(loading.title.as_str(), "Reading this computer…");
        assert_eq!(loading.tiles, 4);
        assert_eq!(loading.consumer_rows, 4);
        assert_eq!(loading.grove_rows, 2);
        for row in loading.sidebar.sections().iter().flat_map(|s| &s.rows) {
            assert_eq!(row.trailing, Trailing::None, "{}", row.title.as_str());
        }
        let failed = reading_failed_view(FailureReason::TimedOut).unwrap();
        assert_eq!(failed.title.as_str(), "Could not read this computer");
        assert_eq!(failed.actions.len(), 1);
        assert_eq!(failed.actions[0].id.as_str(), "retry");
        assert_eq!(failed.actions[0].text.as_str(), "Try again");
    }
}
