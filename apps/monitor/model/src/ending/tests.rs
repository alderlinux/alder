use alder_proc::end::ForceQuitPermit;
use alder_proc::{AppKey, Pid, StartTime};
use proptest::prelude::*;

use super::*;

const ME: Uid = Uid::new(1000);
const ROOT: Uid = Uid::new(0);

fn process(pid: u32) -> ProcessRef {
    ProcessRef::new(Pid::new(pid), StartTime::new(7))
}

fn row(name: &str) -> RowKey {
    RowKey {
        group: ProcessGroup::App(AppKey::new(name)),
        command: None,
        process: None,
    }
}

fn target(processes: &[(u32, Option<Uid>)]) -> Target {
    Target {
        row: row("editor"),
        title: "Editor".into(),
        processes: processes.iter().map(|&(p, o)| (process(p), o)).collect(),
        viewer: Some(ME),
    }
}

/// Answer a window close with the number of windows it found.
fn asked(
    ending: &mut Ending,
    commands: &[Command],
    windows: Option<usize>,
    now: u64,
) -> Vec<Command> {
    let [Command::CloseWindows { job, .. }] = commands else {
        panic!("not a close: {commands:?}");
    };
    ending.step(Event::Asked {
        job: *job,
        windows,
        now: Millis::new(now),
    })
}

/// End on a row whose processes have no window.
fn end(ending: &mut Ending, processes: &[(u32, Option<Uid>)]) -> Vec<Command> {
    let commands = ending.step(Event::End(target(processes)));
    match commands[..] {
        [Command::CloseWindows { .. }] => asked(ending, &commands, Some(0), 0),
        _ => commands,
    }
}

fn reply(ending: &mut Ending, command: &Command, outcome: Outcome, now: u64) -> Vec<Command> {
    let Command::Send {
        job,
        process,
        signal,
        ..
    } = *command
    else {
        panic!("not a send: {command:?}");
    };
    ending.step(Event::Delivered {
        job,
        process,
        signal,
        outcome,
        now: Millis::new(now),
    })
}

const SENT: Outcome = Outcome::Delivered(Delivery::Sent);

fn seen(ending: &mut Ending, now: u64, alive: &[u32]) -> Vec<Command> {
    ending.step(Event::Observed {
        now: Millis::new(now),
        alive: alive.iter().map(|&p| process(p)).collect(),
    })
}

fn permits(offer: &Offer) -> Vec<ForceQuitPermit> {
    offer
        .processes
        .iter()
        .map(|&p| ForceQuitPermit::confirmed(p))
        .collect()
}

#[test]
fn force_quit_is_offered_at_ten_seconds_from_delivery_and_not_before() {
    let mut ending = Ending::default();
    let sends = end(&mut ending, &[(1, Some(ME))]);
    assert!(
        seen(&mut ending, 60_000, &[1]).is_empty(),
        "not yet delivered"
    );
    reply(&mut ending, &sends[0], SENT, 60_000);
    assert!(seen(&mut ending, 69_999, &[1]).is_empty());
    let commands = seen(&mut ending, 70_000, &[1]);
    let [Command::Offer(job)] = commands[..] else {
        panic!("{commands:?}");
    };
    assert!(seen(&mut ending, 90_000, &[1]).is_empty(), "offered once");
    let status = ending.status(&row("editor")).unwrap();
    assert_eq!((status.asked, status.force_quit), (Some(30), true));
    let offer = ending.offer(job).unwrap().unwrap();
    assert_eq!(offer.confirm.cancel().text.as_str(), "Keep waiting");
    assert!(
        offer
            .confirm
            .body()
            .as_str()
            .contains("its process at once")
    );
    // Keeping waiting sends nothing; the row can ask again.
    assert_eq!(ending.step(Event::Review(job)), [Command::Offer(job)]);
    let kill = ending.step(Event::ForceQuit {
        job,
        permits: permits(&offer),
        now: Millis::new(91_000),
    });
    assert!(matches!(
        kill[..],
        [Command::Send {
            signal: Signal::Kill,
            route: Route::User,
            ..
        }]
    ));
    reply(&mut ending, &kill[0], SENT, 91_000);
    seen(&mut ending, 92_000, &[]);
    assert!(ending.status(&row("editor")).is_none());
}

#[test]
fn an_app_with_windows_is_asked_to_close_them_and_gets_no_signal_before_force_quit() {
    let mut ending = Ending::default();
    let close = ending.step(Event::End(target(&[(1, Some(ME)), (3, Some(ME))])));
    assert!(
        asked(&mut ending, &close, Some(1), 5_000).is_empty(),
        "no signal"
    );
    assert!(seen(&mut ending, 14_999, &[1, 3]).is_empty());
    let commands = seen(&mut ending, 15_000, &[1, 3]);
    let [Command::Look { job, ref processes }] = commands[..] else {
        panic!("{commands:?}");
    };
    assert_eq!(processes.len(), 2);
    assert_eq!(
        ending.step(Event::Looked {
            job,
            windows: Some(1)
        }),
        [Command::Offer(job)]
    );
    let offer = ending.offer(job).unwrap().unwrap();
    assert!(
        offer
            .confirm
            .body()
            .as_str()
            .contains("asking you something")
    );
    // Once the window has gone, the same job says no such thing.
    assert_eq!(ending.step(Event::Review(job)).len(), 1);
    ending.step(Event::Looked {
        job,
        windows: Some(0),
    });
    let closed = ending.offer(job).unwrap().unwrap();
    assert!(
        !closed
            .confirm
            .body()
            .as_str()
            .contains("asking you something")
    );
    let kill = ending.step(Event::ForceQuit {
        job,
        permits: permits(&offer),
        now: Millis::new(16_000),
    });
    assert_eq!(kill.len(), 2);
}

#[test]
fn nothing_is_asked_where_the_windows_cannot_be_read() {
    let mut ending = Ending::default();
    let close = ending.step(Event::End(target(&[(1, Some(ME))])));
    assert_eq!(
        asked(&mut ending, &close, None, 0),
        [Command::Refused("Editor".into())]
    );
    assert!(ending.status(&row("editor")).is_none());
    assert!(seen(&mut ending, 20_000, &[1]).is_empty());
}

#[test]
fn a_reused_pid_receives_nothing() {
    let mut ending = Ending::default();
    let sends = end(&mut ending, &[(1, Some(ME))]);
    reply(&mut ending, &sends[0], SENT, 0);
    // Pid 1 now names a process with another start time.
    let other = ProcessRef::new(Pid::new(1), StartTime::new(8));
    let commands = ending.step(Event::Observed {
        now: Millis::new(20_000),
        alive: [other].into(),
    });
    assert!(commands.is_empty());
    assert!(ending.status(&row("editor")).is_none());
}

#[test]
fn a_permit_for_another_start_time_kills_nothing() {
    let mut ending = Ending::default();
    let sends = end(&mut ending, &[(1, Some(ME))]);
    reply(&mut ending, &sends[0], SENT, 0);
    let [Command::Offer(job)] = seen(&mut ending, 10_000, &[1])[..] else {
        panic!();
    };
    let wrong = ForceQuitPermit::confirmed(ProcessRef::new(Pid::new(1), StartTime::new(8)));
    for permits in [vec![], vec![wrong]] {
        let now = Millis::new(11_000);
        assert!(
            ending
                .step(Event::ForceQuit { job, permits, now })
                .is_empty()
        );
    }
}

#[test]
fn unknown_owners_fail_closed_and_a_cancelled_password_stops_the_rest() {
    let mut ending = Ending::default();
    assert!(end(&mut ending, &[(1, None)]).is_empty());
    let mut nobody = target(&[(1, Some(ME))]);
    nobody.viewer = None;
    assert_eq!(
        ending.step(Event::End(nobody)),
        [Command::Refused("Editor".into())]
    );
    let sends = end(&mut ending, &[(2, Some(ROOT)), (3, Some(ROOT))]);
    assert_eq!(sends.len(), 1, "one password at a time");
    assert_eq!(
        reply(&mut ending, &sends[0], Outcome::Refused, 0),
        [Command::Refused("Editor".into())]
    );
    assert!(ending.status(&row("editor")).is_none());
}

#[derive(Clone, Debug)]
enum Step {
    End(Vec<u32>),
    Reply(usize, u8),
    Answer(usize, u8),
    Tick(u64, Vec<u32>),
    Confirm(u64, Vec<u32>),
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let pids = || prop::sample::subsequence(vec![1u32, 2, 3, 4], 0..=4);
    prop::collection::vec(
        prop_oneof![
            pids().prop_map(Step::End),
            (0usize..8, 0u8..3).prop_map(|(i, o)| Step::Reply(i, o)),
            (0usize..8, 0u8..3).prop_map(|(i, w)| Step::Answer(i, w)),
            (0u64..8_000, pids()).prop_map(|(t, p)| Step::Tick(t, p)),
            (0u64..8_000, pids()).prop_map(|(t, p)| Step::Confirm(t, p)),
        ],
        0..120,
    )
}

proptest! {
    /// MN5 and PS3 over generated presses, replies, readings and dialogs: a
    /// signal is sent only once the window list has answered, never Terminate
    /// where it found a window or could not be read; each signal goes by its owner's route, only to a process End named; Kill only
    /// with a permit for that process, ten seconds or more after it was asked
    /// (its own Terminate delivered, or its app's windows asked to close); and a process a reading no longer holds gets
    /// nothing more.
    #[test]
    fn mn5_signals_follow_owner_permit_and_time(steps in steps()) {
        // Even pids belong to root.
        let owner = |p: u32| if p.is_multiple_of(2) { ROOT } else { ME };
        let mut ending = Ending::default();
        let mut now = 0u64;
        let mut pending: Vec<Command> = Vec::new();
        let mut named = BTreeSet::new();
        let mut terminated = BTreeMap::new();
        let mut jobs = BTreeSet::new();
        let mut permitted = BTreeSet::new();
        let mut gone = BTreeSet::new();
        // Closes not yet answered, and what each job's answer was.
        let mut closing: Vec<(JobId, Vec<ProcessRef>)> = Vec::new();
        let mut windowless = BTreeSet::new();
        for step in steps {
            let commands = match step {
                Step::End(pids) => {
                    let list: Vec<_> = pids.iter().map(|&p| (p, Some(owner(p)))).collect();
                    named.extend(pids.iter().map(|&p| process(p)));
                    for p in &pids {
                        gone.remove(&process(*p));
                    }
                    ending.step(Event::End(target(&list)))
                }
                Step::Reply(i, o) if !pending.is_empty() => {
                    let command = pending.remove(i % pending.len());
                    let outcome = [SENT, Outcome::Delivered(Delivery::Gone), Outcome::Refused]
                        [usize::from(o)];
                    // Keyed by job: a late reply for an earlier End says
                    // nothing about a later one.
                    if let Command::Send { job, process, signal: Signal::Terminate, .. } = command
                        && outcome == SENT
                    {
                        terminated.insert((job, process), now);
                    }
                    reply(&mut ending, &command, outcome, now)
                }
                Step::Reply(..) => Vec::new(),
                Step::Answer(i, w) if !closing.is_empty() => {
                    let (job, processes) = closing.remove(i % closing.len());
                    let windows = [Some(0), Some(2), None][usize::from(w)];
                    if windows == Some(0) {
                        windowless.insert(job);
                    }
                    if windows == Some(2) {
                        for process in processes {
                            terminated.insert((job, process), now);
                        }
                    }
                    ending.step(Event::Asked { job, windows, now: Millis::new(now) })
                }
                Step::Answer(..) => Vec::new(),
                Step::Tick(t, alive) => {
                    now += t;
                    for p in 1..=4 {
                        if !alive.contains(&p) {
                            gone.insert(process(p));
                        }
                    }
                    seen(&mut ending, now, &alive)
                }
                Step::Confirm(t, pids) => {
                    now += t;
                    let permits: Vec<_> = pids
                        .iter()
                        .map(|&p| ForceQuitPermit::confirmed(process(p)))
                        .collect();
                    permitted.extend(pids.iter().map(|&p| process(p)));
                    jobs.iter()
                        .flat_map(|&job| ending.step(Event::ForceQuit {
                            job,
                            permits: permits.clone(),
                            now: Millis::new(now),
                        }))
                        .collect()
                }
            };
            for command in commands {
                if let Command::CloseWindows { job, processes } = command {
                    jobs.insert(job);
                    prop_assert!(processes.iter().all(|p| named.contains(p)));
                    closing.push((job, processes));
                } else if let Command::Send { job, process, route, signal } = command {
                    prop_assert!(signal == Signal::Kill || windowless.contains(&job));
                    prop_assert!(named.contains(&process));
                    let mine = owner(process.pid.get()) == ME;
                    prop_assert_eq!(route == Route::User, mine);
                    if signal == Signal::Kill {
                        prop_assert!(permitted.contains(&process));
                        prop_assert!(!gone.contains(&process));
                        let asked = terminated.get(&(job, process)).copied();
                        prop_assert!(asked.is_some_and(|at| now - at >= 10_000));
                    }
                    pending.push(command);
                }
            }
        }
    }
}
