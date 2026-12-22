use alder_proc::{Bytes, ProcRecord, ProcSnapshot, ProcessRef, StartTime};
use proptest::prelude::*;

use super::*;
use crate::{fixtures, overview::overview};

fn page(r: &Readings) -> StoragePage {
    overview(r).storage_page.unwrap()
}

fn drive(removable: bool) -> Drive {
    Drive {
        name: if removable { "Stick" } else { "This laptop" }.into(),
        mount: "/run/media/ada/stick".into(),
        removable,
        used: Bytes::new(300_000_000_000),
        total: Bytes::new(512_000_000_000),
    }
}

#[test]
fn a_missing_source_shows_nothing_and_drives_stay() {
    let mut r = fixtures::apps_rust_open().unwrap();
    r.disk = Transfers::default();
    r.previous_processes = None;
    r.drives = vec![drive(false), drive(true)];
    let p = page(&r);
    assert!(p.chart.is_none() && p.writers.is_empty());
    assert_eq!(p.drives.len(), 2);
    assert_eq!(p.headline.as_str(), "212 GB of 512 GB is free.");
    assert_eq!(p.drives[1].note.as_str(), "Eject in Files");
    assert!(
        p.drives[1]
            .detail
            .as_str()
            .starts_with("Mounted at /run/media")
    );
}

#[test]
fn writing_is_solid_reading_dashed_on_one_axis() {
    let mut r = fixtures::apps_rust_open().unwrap();
    r.disk = Transfers {
        written: Some(BytesPerSec::new(36_000_000)),
        read: Some(BytesPerSec::new(1_400_000)),
        written_history: vec![0, 36_000_000],
        read_history: vec![18_000_000, 1_400_000],
    };
    let chart = page(&r).chart.unwrap();
    let [written, read] = &chart.chart.lines[..] else {
        panic!("two lines");
    };
    assert!(!written.dashed && read.dashed);
    assert_eq!(chart.top.as_str(), "50 MB/s");
    assert_eq!(written.series.points[1].get(), 720);
    assert_eq!(read.series.points[0].get(), 360);
}

fn named(listed: &[Writer]) -> Vec<&str> {
    listed.iter().map(|w| w.name.as_str()).collect()
}

#[test]
fn writers_are_ranked_and_a_grove_is_named() {
    let w = page(&fixtures::storage_drives().unwrap()).writers;
    assert_eq!(named(&w), ["rustc in rust", "rust-analyzer in rust"]);
    assert!(w[0].chip.is_some());
    assert_eq!(w[0].rate.as_str(), "36 MB/s");
}

proptest! {
    /// MN2 for writers: a process with no counter, a counter that went back or
    /// only a namesake under its pid earlier adds nothing to any rate.
    #[test]
    fn mn2_an_unmeasured_writer_is_never_listed(broken in prop::collection::vec(0u8..3, 8)) {
        let mut r = fixtures::storage_drives().unwrap();
        let mut records: Vec<ProcRecord> = r.processes.records().to_vec();
        let mut before: Vec<ProcRecord> = r.previous_processes.as_ref().unwrap().records().to_vec();
        let workers = records.iter_mut().filter(|p| p.command.as_str() == "rustc");
        for (p, how) in workers.zip(&broken) {
            match how {
                0 => p.usage.written = None,
                1 => {
                    let old = before.iter_mut().find(|o| o.process == p.process).unwrap();
                    old.usage.written = Some(Bytes::new(u64::MAX));
                }
                _ => p.process = ProcessRef::new(p.process.pid, StartTime::new(99)),
            }
        }
        let at = r.previous_processes.as_ref().unwrap().at();
        r.previous_processes = Some(ProcSnapshot::new(at, before).unwrap());
        r.processes = ProcSnapshot::new(r.processes.at(), records).unwrap();
        let listed = page(&r).writers;
        prop_assert!(!named(&listed).contains(&"rustc in rust"), "{listed:?}");
    }
}
