use alder_proc::{CgroupPath, GroveKey, Millis};
use groves_core::{
    fake::FakeGroves,
    port::{GroveJobs, GroveResources, Groves, Row},
};
use proptest::prelude::*;

use super::*;

const RUST: &str = "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-rust.scope";
const OTHER: &str = "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-other.scope";

fn path(text: &str) -> CgroupPath {
    CgroupPath::parse(text).unwrap()
}

fn rows() -> Directory {
    let fake = FakeGroves::new(
        "/home/alder/Groves",
        &[Row {
            name: "rust".into(),
            image: "docker.io/library/fedora:45".into(),
            state: "running".into(),
            updates: 0,
            is_default: true,
        }],
    );
    Directory::join(fake.list().unwrap(), fake.resources().unwrap()).unwrap()
}

fn sampled(now: u64, containers: &[&str]) -> Event {
    Event::Sampled {
        now: Millis::new(now),
        containers: containers.iter().map(|c| path(c)).collect(),
    }
}

#[test]
fn opening_asks_once_and_a_covered_table_asks_nothing_more() {
    let mut link = Link::default();
    assert_eq!(link.step(Event::Opened), Command::Ask);
    assert_eq!(link.step(sampled(20_000, &[RUST])), Command::None);
    assert_eq!(
        link.step(Event::Answered(Answer::Rows(rows()))),
        Command::None
    );
    for now in [30_000, 60_000, 600_000] {
        assert_eq!(link.step(sampled(now, &[RUST])), Command::None);
    }
}

#[test]
fn an_unknown_or_vanished_container_asks_at_most_every_ten_seconds() {
    for table in [&[RUST, OTHER][..], &[]] {
        let mut link = Link::default();
        link.step(sampled(0, &[]));
        link.step(Event::Opened);
        link.step(Event::Answered(Answer::Rows(rows())));
        assert_eq!(link.step(sampled(9_999, table)), Command::None);
        assert_eq!(link.step(sampled(10_000, table)), Command::Ask);
        link.step(Event::Answered(Answer::Rows(rows())));
        assert_eq!(link.step(sampled(19_999, table)), Command::None);
        assert_eq!(link.step(sampled(20_000, table)), Command::Ask);
    }
}

#[test]
fn an_announcement_during_an_ask_is_not_lost() {
    let mut link = Link::default();
    link.step(Event::Opened);
    assert_eq!(link.step(Event::Announced), Command::None);
    assert_eq!(
        link.step(Event::Answered(Answer::Rows(rows()))),
        Command::Ask
    );
    assert_eq!(
        link.step(Event::Answered(Answer::Rows(rows()))),
        Command::None
    );
}

#[test]
fn a_torn_reply_keeps_the_rows_and_an_unreachable_groves_drops_them() {
    let mut link = Link::default();
    link.step(Event::Opened);
    link.step(Event::Answered(Answer::Rows(rows())));
    let known = link.directory().clone();
    link.step(Event::Announced);
    link.step(Event::Answered(Answer::Torn));
    assert_eq!(*link.directory(), known);
    assert_eq!(link.step(sampled(10_000, &[RUST])), Command::Ask);
    link.step(Event::Answered(Answer::Unreachable));
    assert_eq!(*link.directory(), Directory::default());
}

#[test]
fn only_the_users_container_scopes_are_containers() {
    use alder_proc::{Command as Argv, Pid, ProcRecord, ProcSnapshot, ProcessRef};
    let record = |pid, cgroup: &str| ProcRecord {
        process: ProcessRef {
            pid: Pid::new(pid),
            start: alder_proc::StartTime::new(1),
        },
        parent: None,
        command: Argv::new("sleep"),
        cgroup: path(cgroup),
        usage: alder_proc::Usage::ZERO,
    };
    let table = ProcSnapshot::new(
        Millis::new(0),
        vec![
            record(1, &format!("{RUST}/container")),
            record(
                2,
                "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-conmon-rust.scope",
            ),
            record(3, "/machine.slice/libpod-root.scope"),
            record(
                4,
                "/user.slice/user-1000.slice/user@1000.service/app.slice/app-x.scope",
            ),
        ],
    )
    .unwrap();
    assert_eq!(containers(&table), [path(RUST)].into());
}

fn event() -> impl Strategy<Value = Event> {
    let table = prop::sample::subsequence(vec![path(RUST), path(OTHER)], 0..=2);
    prop_oneof![
        Just(Event::Opened),
        Just(Event::Announced),
        Just(Event::Appeared),
        (0u64..3_000, table).prop_map(|(step, c)| Event::Sampled {
            now: Millis::new(step),
            containers: c.into_iter().collect(),
        }),
        prop_oneof![
            Just(Answer::Rows(rows())),
            Just(Answer::Torn),
            Just(Answer::Unreachable)
        ]
        .prop_map(Event::Answered),
    ]
}

proptest! {
    /// One ask in flight; the process table alone never asks twice within ten
    /// seconds; an announcement is always followed by an ask made after it.
    #[test]
    fn asks_are_single_spaced_and_never_miss_an_announcement(
        events in prop::collection::vec(event(), 0..80)
    ) {
        let mut link = Link::default();
        let (mut now, mut last, mut flying, mut owed) = (0u64, None, false, false);
        for mut event in events {
            if let Event::Sampled { now: at, .. } = &mut event {
                now += at.get();
                *at = Millis::new(now);
            }
            // The app only answers what was asked.
            if matches!(event, Event::Answered(_)) && !flying {
                continue;
            }
            if matches!(event, Event::Answered(_)) {
                flying = false;
            }
            if matches!(event, Event::Announced) {
                owed = true;
            }
            let by_table = matches!(event, Event::Sampled { .. });
            if link.step(event) == Command::Ask {
                prop_assert!(!flying);
                if by_table && let Some(last) = last {
                    prop_assert!(now - last >= RETRY.get());
                }
                flying = true;
                owed = false;
                last = Some(now);
            }
            prop_assert!(!owed || flying);
        }
    }
}

fn rows_pinned() -> Directory {
    let fake = FakeGroves::new(
        "/home/alder/Groves",
        &[Row {
            name: "rust".into(),
            image: "docker.io/library/fedora:45".into(),
            state: "running".into(),
            updates: 0,
            is_default: true,
        }],
    );
    Directory::join_with_snapshot(
        fake.list().unwrap(),
        fake.resources().unwrap(),
        &fake.snapshot().unwrap(),
    )
    .unwrap()
}

#[test]
fn live_rows_need_a_snapshot_pin_to_be_stopped_and_drop_it_on_service_loss() {
    let mut link = Link::default();
    link.step(Event::Opened);
    // Version 3 join has no pin, so stop is disabled.
    assert!(!rows().stoppable());
    link.step(Event::Answered(Answer::Rows(rows())));
    assert!(!link.directory().stoppable());
    assert!(
        link.directory()
            .stop_target(&GroveKey::new("rust"))
            .is_none()
    );

    // Version 4 snapshot join carries the exact pin, so stop is enabled.
    link.step(Event::Announced);
    link.step(Event::Answered(Answer::Rows(rows_pinned())));
    assert!(link.directory().stoppable());
    assert!(
        link.directory()
            .stop_target(&GroveKey::new("rust"))
            .is_some()
    );

    // Service loss drops all pins and running rows.
    link.step(Event::Announced);
    link.step(Event::Answered(Answer::Unreachable));
    assert!(!link.directory().stoppable());
    assert!(
        link.directory()
            .stop_target(&GroveKey::new("rust"))
            .is_none()
    );
}

#[test]
fn cgroupfs_64_hex_containers_under_user_are_detected() {
    use alder_proc::{Command as Argv, Pid, ProcRecord, ProcSnapshot, ProcessRef};
    let cgroupfs = format!(
        "/user.slice/user-1000.slice/user@1000.service/user.slice/{}",
        "a".repeat(64)
    );
    let table = ProcSnapshot::new(
        Millis::new(0),
        vec![ProcRecord {
            process: ProcessRef {
                pid: Pid::new(10),
                start: alder_proc::StartTime::new(1),
            },
            parent: None,
            command: Argv::new("cargo"),
            cgroup: path(&format!("{cgroupfs}/container")),
            usage: alder_proc::Usage::ZERO,
        }],
    )
    .unwrap();
    assert_eq!(containers(&table), [path(&cgroupfs)].into());
}

#[test]
fn a_program_is_named_without_its_path_or_arguments() {
    use crate::apps::program;
    assert_eq!(program("/usr/libexec/gcc/cc1 -quiet --token=s3cret"), "cc1");
    assert_eq!(program("rust-analyzer"), "rust-analyzer");
    assert_eq!(program(""), "Process");
}

#[test]
fn a_measured_reading_shows_at_most_one_decimal() {
    use crate::apps::cores;
    assert_eq!(cores(76_808), "7.7");
    assert_eq!(cores(60_000), "6");
    assert_eq!(cores(59_960), "6");
    assert_eq!(cores(25_000), "2.5");
}
