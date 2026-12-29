//! The persisted record: versioned, replaced atomically, and a damaged one is empty and said so.

use alder_domain::ImageDigest;
use alder_fileops::{MemFs, Path, Tree, WriteMode};
use alder_update_core::{Event, Health, Loaded, Record, RecordFile, State, to_kernel};
use proptest::prelude::*;

const RECORD: &str = "/state/record.json";

fn path() -> Path {
    Path::parse(RECORD).expect("the path")
}

fn file() -> RecordFile<MemFs> {
    let fs = MemFs::build().folder("/state").finish().expect("fixture");
    RecordFile::new(fs, path())
}

fn digest(n: u8) -> alder_update_kernel::Digest {
    alder_update_kernel::Digest([n; 32])
}

fn text(n: u8) -> String {
    ImageDigest::parse(&format!("sha256:{}", format!("{n:02x}").repeat(32)))
        .map(|d| d.to_string())
        .expect("a digest")
}

fn put(bytes: &[u8]) -> RecordFile<MemFs> {
    let mut file = file();
    file.tree_mut()
        .write(&path(), bytes, WriteMode::CreateNew)
        .expect("written");
    file
}

fn record(rejected: u8, notified: u8) -> Record {
    Record {
        rejected: vec![digest(rejected)],
        notified: vec![digest(notified), digest(rejected)],
        asked: Some(digest(notified)),
        health: Some(Health::OnTrial(digest(notified), 1)),
        confirmed: vec![digest(rejected)],
        pending_rollback_notice: Some(digest(rejected)),
    }
}

#[test]
fn it_reads_back_what_was_saved() {
    let mut file = file();
    assert_eq!(file.load(), Ok((Record::default(), Loaded::Absent)));
    for r in [record(1, 2), record(3, 4), Record::default()] {
        file.save(&r).expect("saved");
        assert_eq!(file.load(), Ok((r, Loaded::Read)));
    }
    assert_eq!(
        to_kernel(&ImageDigest::parse(&text(7)).expect("d")),
        Some(digest(7))
    );
}

#[test]
fn a_damaged_record_is_empty_and_says_why() {
    for bytes in [
        "",
        "{\"version\":1,\"rejected\":[",
        "[]",
        "{\"version\":0,\"rejected\":[],\"notified\":[]}",
        "{\"version\":1,\"rejected\":[\"latest\"],\"notified\":[]}",
        "{\"version\":1,\"rejected\":[]}",
        "{\"version\":1,\"rejected\":[],\"notified\":[],\"asked\":3}",
        "{\"version\":1,\"rejected\":[],\"notified\":[],\"health\":{\"state\":\"bogus\",\"digest\":\"x\"}}",
        "{\"version\":1,\"rejected\":[],\"notified\":[],\"confirmed\":[\"not-a-digest\"]}",
        "{\"version\":1,\"rejected\":[],\"notified\":[],\"pending_rollback_notice\":42}",
    ] {
        let (record, loaded) = put(bytes.as_bytes()).load().expect("readable");
        assert_eq!(record, Record::default(), "{bytes}");
        assert!(matches!(loaded, Loaded::Damaged(_)), "{bytes}: {loaded:?}");
    }
}

/// Records written before boot-health tracking (version 1 without `health` / `confirmed`)
/// read cleanly and treat the running deployment as `Confirmed` (#1503).
#[test]
fn a_pre_trial_v1_record_reads_as_confirmed() {
    let bytes = format!(
        "{{\"version\":1,\"rejected\":[\"{}\"],\"notified\":[],\"asked\":null}}",
        text(5)
    );
    let (record, loaded) = put(bytes.as_bytes()).load().expect("readable");
    assert_eq!(loaded, Loaded::Read);
    assert_eq!(record.rejected, [digest(5)]);
    assert_eq!(record.health, None);
    assert!(record.confirmed.is_empty());
    assert_eq!(record.pending_rollback_notice, None);

    let (state, cmd) = alder_update_kernel::step(State::resume(record), Event::Booted(digest(1)));
    assert_eq!(cmd, None);
    assert_eq!(state.health(), Some(Health::Confirmed(digest(1))));
}

/// After a rollback the older build reads what the newer one wrote.
#[test]
fn a_newer_record_keeps_what_this_build_knows() {
    let bytes = format!(
        "{{\"version\":2,\"rejected\":[\"{}\"],\"notified\":[],\"later\":true}}",
        text(5)
    );
    let (record, loaded) = put(bytes.as_bytes()).load().expect("readable");
    assert_eq!(loaded, Loaded::Newer(2));
    assert_eq!(record.rejected, [digest(5)]);
}

#[test]
fn a_record_that_cannot_be_read_is_not_taken_for_empty() {
    // A folder where the file should be.
    let fs = MemFs::build().folder(RECORD).finish().expect("fixture");
    assert!(RecordFile::new(fs, path()).load().is_err());
}

/// The disk dies after every effect of a save in turn: the file is the old record or the new one.
#[test]
fn a_save_cut_anywhere_leaves_the_old_record_or_the_new() {
    let (old, new) = (record(1, 2), record(3, 4));
    let mut cuts = 0;
    loop {
        let mut file = file();
        file.save(&old).expect("saved");
        file.tree_mut().cut_after(cuts);
        let saved = file.save(&new);
        file.tree_mut().clear_fault();
        let (found, loaded) = file.load().expect("readable");
        assert_eq!(loaded, Loaded::Read, "cut after {cuts}");
        if saved.is_ok() {
            assert_eq!(found, new);
            break;
        }
        assert!(found == old || found == new, "cut after {cuts}");
        cuts += 1;
    }
    assert!(cuts >= 3, "only {cuts} effects were cut");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]
    #[test]
    fn load_returns_for_any_bytes(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        prop_assert!(put(&bytes).load().is_ok());
    }
}
