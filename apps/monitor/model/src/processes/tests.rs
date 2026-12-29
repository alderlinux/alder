use super::*;
use crate::{
    Directory,
    ending::{Command as EndCommand, Ending, Event as EndEvent, Outcome, Route},
    fixtures, overview,
};
use alder_proc::{
    Delivery, Millis, ProcRecord, ProcSnapshot, ProcessRef, Signal, StartTime,
    machine::{ProcessDetail, Uid},
};
use groves_core::fake::FakeGroves;
use std::collections::BTreeSet;

#[test]
fn all_processes_fixture_defaults_to_cpu_desc_with_grove_chips_and_same_sample_totals() {
    let state = fixtures::named("all-processes").unwrap();
    let r = state.readings.unwrap();
    let view = overview(&r);
    let table = view.processes.unwrap();

    // Process and thread totals come from the exact same snapshot.
    assert_eq!(table.process_count, r.processes.records().len());
    assert_eq!(table.thread_count, Some(2_816));
    assert_eq!(table.summary, "214 processes · 2,816 threads");

    let mut choices = Choices::default();
    choices.select(state.selected_process);
    let shown = table.view(&choices);

    // Default sort is Processor descending.
    assert_eq!(shown.sort, Column::Processor);
    assert!(shown.descending);
    assert_eq!(shown.rows[0].name, "rustc");
    // Selection is set on the busiest rustc process.
    assert_eq!(shown.selected, Some(shown.rows[0].process));

    // Grove chips appear strictly on grove-attributed processes.
    let rustc = &shown.rows[0];
    assert!(matches!(
        &rustc.grove,
        Some(Chip::Grove { name, .. }) if name.as_str() == "rust"
    ));
    let chrome = shown.rows.iter().find(|p| p.name == "chrome").unwrap();
    assert!(chrome.grove.is_none());
    let journald = shown
        .rows
        .iter()
        .find(|p| p.name == "systemd-journald")
        .unwrap();
    assert!(journald.grove.is_none());
    assert_eq!(journald.owner.as_ref().unwrap().as_str(), "root");
    assert_eq!(journald.owner_uid, Some(Uid::new(0)));

    // Unreadable disk counters stay None (MN2), never 0 B/s.
    assert!(chrome.disk.is_none());
    assert!(rustc.disk.is_some());
}

#[test]
fn sortable_headings_order_every_column_and_keep_missing_figures_last() {
    let r = fixtures::all_processes().unwrap();
    let table = overview(&r).processes.unwrap();
    let mut choices = Choices::default();

    for col in Column::ALL {
        choices.sort_by(col);
        let first = table.view(&choices);
        assert_eq!(first.sort, col);
        // Flip direction.
        choices.sort_by(col);
        let second = table.view(&choices);
        assert_eq!(second.descending, !first.descending);
    }

    // Sorting by Disk puts readable rates first and omitted rates last in BOTH directions.
    choices = Choices::default();
    choices.sort_by(Column::Disk);
    let desc = table.view(&choices);
    assert!(desc.descending);
    assert!(desc.rows.first().unwrap().disk_rate.is_some());
    assert!(desc.rows.last().unwrap().disk_rate.is_none());

    choices.sort_by(Column::Disk);
    let asc = table.view(&choices);
    assert!(!asc.descending);
    assert!(asc.rows.first().unwrap().disk_rate.is_some());
    assert!(asc.rows.last().unwrap().disk_rate.is_none());
}

#[test]
fn selection_follows_pid_and_start_time_through_sort_and_refresh_and_drops_on_exit_or_reuse() {
    let mut r = fixtures::all_processes().unwrap();
    let table1 = overview(&r).processes.unwrap();
    let chosen = table1
        .rows
        .iter()
        .find(|p| p.name == "rust-analyzer")
        .unwrap()
        .process;

    let mut choices = Choices::default();
    choices.select(Some(chosen));
    assert_eq!(table1.view(&choices).selected, Some(chosen));

    // Sorting by Name moves the row to a different position, selection stays.
    choices.sort_by(Column::Name);
    let sorted = table1.view(&choices);
    assert_eq!(sorted.selected, Some(chosen));

    // Reusing the same PID with a DIFFERENT start_time drops selection!
    let mut reused_records = r.processes.records().to_vec();
    for rec in &mut reused_records {
        if rec.process == chosen {
            rec.process = ProcessRef::new(chosen.pid, StartTime::new(chosen.start.get() + 99));
        }
    }
    r.processes = ProcSnapshot::new(r.processes.at(), reused_records).unwrap();
    let table2 = overview(&r).processes.unwrap();
    choices.reconcile(&table2);
    assert_eq!(choices.selected, None);
    assert_eq!(table2.view(&choices).selected, None);

    // Exiting drops selection too.
    let target2 = table2.rows[0].process;
    choices.select(Some(target2));
    let remaining: Vec<ProcRecord> = r
        .processes
        .records()
        .iter()
        .filter(|p| p.process != target2)
        .cloned()
        .collect();
    r.processes = ProcSnapshot::new(r.processes.at(), remaining).unwrap();
    let table3 = overview(&r).processes.unwrap();
    choices.reconcile(&table3);
    assert_eq!(choices.selected, None);
}

#[test]
fn end_machine_handles_disappearance_unknown_ownership_and_admin_route_with_fakes() {
    let mut r = fixtures::all_processes().unwrap();
    // Remove detail for one process to test unknown ownership.
    let unknown_proc = r
        .processes
        .records()
        .iter()
        .find(|p| p.command.as_str() == "code")
        .unwrap()
        .process;
    r.details.remove(&unknown_proc);

    let table = overview(&r).processes.unwrap();
    // 1. Unknown ownership -> owner omitted, thread total omitted (MN2), and NO End target!
    assert_eq!(table.thread_count, None);
    assert!(!table.summary.contains("threads"));
    let unknown_row = table
        .rows
        .iter()
        .find(|p| p.process == unknown_proc)
        .unwrap();
    assert!(unknown_row.owner.is_none());
    assert!(unknown_row.end.is_none());

    // 2. Root-owned process -> uses authorised Route::Admin, never Route::User (MN5).
    let root_row = table
        .rows
        .iter()
        .find(|p| p.name == "systemd-journald")
        .unwrap();
    let root_target = root_row.end.clone().unwrap();
    let mut ending = Ending::default();
    let cmds = ending.step(EndEvent::End(root_target));
    let [EndCommand::CloseWindows { job, .. }] = cmds.as_slice() else {
        panic!("expected CloseWindows, got {cmds:?}");
    };
    let send_cmds = ending.step(EndEvent::Asked {
        job: *job,
        windows: Some(0),
        now: Millis::new(100),
    });
    assert_eq!(
        send_cmds,
        vec![EndCommand::Send {
            job: *job,
            process: root_row.process,
            route: Route::Admin,
            signal: Signal::Terminate,
        }]
    );

    // 3. Disappearance: process exits before/at delivery -> Delivery::Gone clears the job.
    let user_row = table.rows.iter().find(|p| p.name == "rustc").unwrap();
    let user_target = user_row.end.clone().unwrap();
    let cmds = ending.step(EndEvent::End(user_target));
    let [EndCommand::CloseWindows { job: user_job, .. }] = cmds.as_slice() else {
        panic!("expected CloseWindows");
    };
    let send_cmds = ending.step(EndEvent::Asked {
        job: *user_job,
        windows: Some(0),
        now: Millis::new(200),
    });
    assert_eq!(
        send_cmds,
        vec![EndCommand::Send {
            job: *user_job,
            process: user_row.process,
            route: Route::User,
            signal: Signal::Terminate,
        }]
    );
    // Process disappeared before signal landed.
    ending.step(EndEvent::Delivered {
        job: *user_job,
        process: user_row.process,
        signal: Signal::Terminate,
        outcome: Outcome::Delivered(Delivery::Gone),
        now: Millis::new(250),
    });
    assert!(ending.status_of_process(user_row.process).is_none());

    // Observation without root process clears its job too.
    ending.step(EndEvent::Delivered {
        job: *job,
        process: root_row.process,
        signal: Signal::Terminate,
        outcome: Outcome::Delivered(Delivery::Sent),
        now: Millis::new(300),
    });
    assert!(ending.status_of_process(root_row.process).is_some());
    ending.step(EndEvent::Observed {
        now: Millis::new(1_000),
        alive: BTreeSet::new(),
    });
    assert!(ending.status_of_process(root_row.process).is_none());
}

#[test]
fn groves_down_removes_grove_chips_and_refuses_to_signal_unnamed_containers() {
    let mut r = fixtures::apps_groves_down().unwrap();
    let me = Uid::new(1000);
    r.viewer = Some(me);
    r.details = r
        .processes
        .records()
        .iter()
        .map(|p| {
            (
                p.process,
                ProcessDetail {
                    owner: me,
                    threads: 1,
                },
            )
        })
        .collect();
    r.groves = Directory::from_port(&FakeGroves::unavailable());

    let table = overview(&r).processes.unwrap();
    // No process carries a grove chip when Groves is unavailable.
    assert!(table.rows.iter().all(|row| row.grove.is_none()));
    // Container processes in Other offer no End target.
    for row in table.rows.iter().filter(|row| row.name == "rustc") {
        assert!(row.end.is_none());
    }
    // PID 1 is never offered End, while normal host app processes offer End.
    assert!(
        table
            .rows
            .iter()
            .find(|row| row.process.pid.get() == 1)
            .unwrap()
            .end
            .is_none()
    );
    let chrome = table
        .rows
        .iter()
        .find(|row| row.name == "chrome" && row.process.pid.get() != 1)
        .unwrap();
    assert!(chrome.end.is_some());
}
