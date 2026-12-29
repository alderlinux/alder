//! On-demand pump and idle-exit scheduling for `alder-backupd` (#1474).
//!
//! `Engine::pump()` only needs a 250 ms timer while a backup or restore job is running. When
//! idle with "back up when this drive is connected" on, no periodic timer is armed at all:
//! drives arrive via `VolumeMonitor` signals and D-Bus calls arrive on the main loop. When idle
//! with the switch off, a single one-shot timer enforces `IDLE_EXIT`.

use std::time::Duration;

/// Pure scheduling state for the 250 ms pump timer and the one-shot idle-exit timer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PumpState {
    /// Whether the 250 ms pump timer is currently running.
    pub pump_active: bool,
    /// Whether the one-shot idle-exit timer is currently armed.
    pub idle_timer_armed: bool,
    /// Whether the currently active job was started automatically by drive connection.
    pub started_by_drive: bool,
}

/// Timer side-effect requested by a [`PumpState`] transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PumpAction {
    /// Cancel any idle-exit timer and start the 250 ms pump timer.
    StartPump,
    /// Keep the 250 ms pump timer running.
    ContinuePump,
    /// Stop the 250 ms pump timer (`ControlFlow::Break`), optionally sending the completion
    /// notification and optionally arming the one-shot idle-exit timer.
    StopPump { notify: bool, arm_idle_exit: bool },
    /// Cancel the armed one-shot idle-exit timer without starting the pump.
    CancelIdleExit,
    /// Arm (or reschedule) the one-shot idle-exit timer.
    ResetIdleExit,
    /// Release the application hold so the daemon exits cleanly.
    ExitNow,
    /// Leave timers unchanged.
    Noop,
}

impl PumpState {
    /// A backup or restore job has just started (via D-Bus or drive connect).
    pub fn on_job_started(&mut self, by_drive: bool) -> PumpAction {
        if by_drive {
            self.started_by_drive = true;
        }
        self.idle_timer_armed = false;
        if self.pump_active {
            PumpAction::Noop
        } else {
            self.pump_active = true;
            PumpAction::StartPump
        }
    }

    /// One 250 ms tick after calling `engine.pump()`.
    pub fn on_pump_tick(&mut self, still_running: bool, keep_alive: bool) -> PumpAction {
        if still_running {
            return PumpAction::ContinuePump;
        }
        self.pump_active = false;
        let notify = std::mem::take(&mut self.started_by_drive);
        let arm_idle_exit = !keep_alive;
        self.idle_timer_armed = arm_idle_exit;
        PumpAction::StopPump {
            notify,
            arm_idle_exit,
        }
    }

    /// Any non-job D-Bus activity, settings change, or startup check.
    pub fn on_activity(&mut self, running: bool, keep_alive: bool) -> PumpAction {
        if self.pump_active {
            // The active 250 ms pump will observe completion on its next tick, deliver the final
            // status, and arm the idle-exit timer if `!keep_alive`.
            return PumpAction::Noop;
        }
        if running {
            self.idle_timer_armed = false;
            self.pump_active = true;
            return PumpAction::StartPump;
        }
        if keep_alive {
            if self.idle_timer_armed {
                self.idle_timer_armed = false;
                return PumpAction::CancelIdleExit;
            }
            return PumpAction::Noop;
        }
        self.idle_timer_armed = true;
        PumpAction::ResetIdleExit
    }

    /// The one-shot idle-exit timer fired.
    pub fn on_idle_timer_fired(
        &mut self,
        running: bool,
        keep_alive: bool,
        idle_elapsed: bool,
    ) -> PumpAction {
        self.idle_timer_armed = false;
        if running || keep_alive {
            return PumpAction::Noop;
        }
        if idle_elapsed {
            return PumpAction::ExitNow;
        }
        self.idle_timer_armed = true;
        PumpAction::ResetIdleExit
    }
}

/// Remaining delay before the idle-exit timer should fire.
#[must_use]
pub fn remaining_idle_delay(idle_exit: Duration, idle_for: Duration) -> Duration {
    idle_exit
        .saturating_sub(idle_for)
        .max(Duration::from_millis(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};

    #[test]
    fn idle_with_when_connected_arms_zero_timers() {
        let mut state = PumpState::default();
        assert_eq!(state.on_activity(false, true), PumpAction::Noop);
        assert!(!state.pump_active);
        assert!(!state.idle_timer_armed);
    }

    #[test]
    fn job_start_starts_pump_and_completion_stops_it() {
        let mut state = PumpState::default();
        assert_eq!(state.on_job_started(false), PumpAction::StartPump);
        assert!(state.pump_active && !state.idle_timer_armed);
        assert_eq!(state.on_pump_tick(true, true), PumpAction::ContinuePump);
        assert_eq!(
            state.on_pump_tick(false, true),
            PumpAction::StopPump {
                notify: false,
                arm_idle_exit: false,
            }
        );
        assert!(!state.pump_active && !state.idle_timer_armed);
    }

    #[test]
    fn drive_connected_job_notifies_once_and_restarts_on_next_connection() {
        let mut state = PumpState::default();
        assert_eq!(state.on_job_started(true), PumpAction::StartPump);
        assert_eq!(
            state.on_pump_tick(false, true),
            PumpAction::StopPump {
                notify: true,
                arm_idle_exit: false,
            }
        );
        assert!(!state.pump_active && !state.idle_timer_armed && !state.started_by_drive);

        // Reconnecting the drive later restarts the pump cleanly.
        assert_eq!(state.on_job_started(true), PumpAction::StartPump);
        assert!(state.pump_active && state.started_by_drive);
        assert_eq!(
            state.on_pump_tick(false, true),
            PumpAction::StopPump {
                notify: true,
                arm_idle_exit: false,
            }
        );
        assert!(!state.pump_active && !state.idle_timer_armed);
    }

    #[test]
    fn idle_without_when_connected_arms_single_idle_exit_and_cancels_when_toggled() {
        let mut state = PumpState::default();
        assert_eq!(state.on_activity(false, false), PumpAction::ResetIdleExit);
        assert!(!state.pump_active && state.idle_timer_armed);

        // Turning "when connected" on cancels the idle-exit timer so zero timers remain.
        assert_eq!(state.on_activity(false, true), PumpAction::CancelIdleExit);
        assert!(!state.pump_active && !state.idle_timer_armed);

        // Turning it off arms the one-shot idle exit; when elapsed it exits.
        assert_eq!(state.on_activity(false, false), PumpAction::ResetIdleExit);
        assert_eq!(
            state.on_idle_timer_fired(false, false, false),
            PumpAction::ResetIdleExit
        );
        assert_eq!(
            state.on_idle_timer_fired(false, false, true),
            PumpAction::ExitNow
        );
        assert!(!state.idle_timer_armed);
    }

    #[test]
    fn glib_pump_timer_stops_when_idle_and_restarts_on_next_job() {
        let ctx = glib::MainContext::new();
        let state = Arc::new(Mutex::new(PumpState::default()));
        let running = Arc::new(AtomicBool::new(false));
        let ticks = Arc::new(AtomicU32::new(0));

        let run_for = |ms: u64| {
            let main_loop = glib::MainLoop::new(Some(&ctx), false);
            let quit_loop = main_loop.clone();
            let stop = glib::timeout_source_new(
                Duration::from_millis(ms),
                None,
                glib::Priority::DEFAULT,
                move || {
                    quit_loop.quit();
                    glib::ControlFlow::Break
                },
            );
            stop.attach(Some(&ctx));
            main_loop.run();
        };

        let start_pump = {
            let (state, running, ticks, ctx) = (
                Arc::clone(&state),
                Arc::clone(&running),
                Arc::clone(&ticks),
                ctx.clone(),
            );
            move |by_drive: bool| {
                let action = state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .on_job_started(by_drive);
                if action == PumpAction::StartPump {
                    let (state, running, ticks) =
                        (Arc::clone(&state), Arc::clone(&running), Arc::clone(&ticks));
                    let source = glib::timeout_source_new(
                        Duration::from_millis(10),
                        None,
                        glib::Priority::DEFAULT,
                        move || {
                            let count = ticks.fetch_add(1, Ordering::SeqCst) + 1;
                            // Finish after 2 ticks per job.
                            if count.is_multiple_of(2) {
                                running.store(false, Ordering::SeqCst);
                            }
                            let action = state
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .on_pump_tick(running.load(Ordering::SeqCst), true);
                            match action {
                                PumpAction::ContinuePump => glib::ControlFlow::Continue,
                                PumpAction::StopPump { .. } => glib::ControlFlow::Break,
                                _ => glib::ControlFlow::Break,
                            }
                        },
                    );
                    source.attach(Some(&ctx));
                }
            }
        };

        // Job 1 (drive-connected): runs 2 ticks then stops cleanly.
        running.store(true, Ordering::SeqCst);
        start_pump(true);
        run_for(80);
        assert_eq!(
            ticks.load(Ordering::SeqCst),
            2,
            "timer must stop once idle, not keep waking"
        );
        assert!(!state.lock().unwrap_or_else(|e| e.into_inner()).pump_active);

        // Idle window with zero wake-ups.
        run_for(50);
        assert_eq!(ticks.load(Ordering::SeqCst), 2, "no ticks while idle");

        // Job 2 (later drive connect): restarts pump and runs 2 more ticks, then stops.
        running.store(true, Ordering::SeqCst);
        start_pump(true);
        run_for(80);
        assert_eq!(ticks.load(Ordering::SeqCst), 4);
        assert!(!state.lock().unwrap_or_else(|e| e.into_inner()).pump_active);
    }

    #[derive(Clone, Copy, Debug)]
    enum Step {
        JobStart(bool),
        Tick {
            still_running: bool,
            keep_alive: bool,
        },
        Activity {
            running: bool,
            keep_alive: bool,
        },
        IdleFire {
            running: bool,
            keep_alive: bool,
            elapsed: bool,
        },
    }

    fn step_strategy() -> impl Strategy<Value = Step> {
        prop_oneof![
            any::<bool>().prop_map(Step::JobStart),
            (any::<bool>(), any::<bool>()).prop_map(|(still_running, keep_alive)| Step::Tick {
                still_running,
                keep_alive,
            }),
            (any::<bool>(), any::<bool>()).prop_map(|(running, keep_alive)| Step::Activity {
                running,
                keep_alive,
            }),
            (any::<bool>(), any::<bool>(), any::<bool>()).prop_map(
                |(running, keep_alive, elapsed)| Step::IdleFire {
                    running,
                    keep_alive,
                    elapsed,
                }
            ),
        ]
    }

    proptest! {
        /// Pump timer and idle-exit timer are never armed simultaneously, and an idle daemon
        /// with `keep_alive` on never keeps any timer armed.
        #[test]
        fn timers_are_mutually_exclusive_and_zero_when_idle_keep_alive(
            steps in proptest::collection::vec(step_strategy(), 0..40)
        ) {
            let mut state = PumpState::default();
            for step in steps {
                match step {
                    Step::JobStart(by_drive) => {
                        let _ = state.on_job_started(by_drive);
                    }
                    Step::Tick { still_running, keep_alive } => {
                        if state.pump_active {
                            let _ = state.on_pump_tick(still_running, keep_alive);
                            if !still_running && keep_alive {
                                prop_assert!(!state.pump_active);
                                prop_assert!(!state.idle_timer_armed);
                            }
                        }
                    }
                    Step::Activity { running, keep_alive } => {
                        let _ = state.on_activity(running, keep_alive);
                        if !running && keep_alive {
                            prop_assert!(!state.idle_timer_armed);
                        }
                    }
                    Step::IdleFire { running, keep_alive, elapsed } => {
                        if state.idle_timer_armed {
                            let _ = state.on_idle_timer_fired(running, keep_alive, elapsed);
                        }
                    }
                }
                prop_assert!(!(state.pump_active && state.idle_timer_armed));
            }
        }
    }
}
