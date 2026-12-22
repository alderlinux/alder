use super::*;
use alder_fileops::{FileSpec, MemFs};
use proptest::prelude::*;

fn p(s: &str) -> Path {
    let Ok(path) = Path::parse(s) else {
        panic!("bad path")
    };
    path
}

fn empty() -> MemFs {
    let Ok(fs) = MemFs::build().folder("/state").finish() else {
        panic!("no fs")
    };
    fs
}

fn store() -> Store {
    Store::new(p("/state"))
}

fn sample(id: u128, text: &str) -> Draft {
    Draft {
        id: DraftId::new(id),
        path: Some(p("/home/a.txt")),
        untitled: None,
        reason: Reason::SaveFailed,
        line_ending: LineEnding::Crlf,
        bom: false,
        final_newline: true,
        loaded: Some(Loaded {
            size: 4,
            mtime: 7,
            sha256: [9; 32],
        }),
        changed: 11,
        text: text.into(),
        base: Some(b"old\n".to_vec()),
    }
}

/// Every node under the state folder, with its bytes.
fn snapshot(fs: &MemFs, dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut all = Vec::new();
    for entry in fs.list(dir).unwrap_or_default() {
        let path = dir.join(&entry.name);
        if entry.kind == EntryKind::Folder {
            all.push((path.to_string(), Vec::new()));
            all.extend(snapshot(fs, &path));
        } else {
            all.push((path.to_string(), fs.read(&path).unwrap_or_default()));
        }
    }
    all
}

#[test]
fn a_draft_and_a_session_round_trip_and_leave_nothing_behind() {
    let (mut fs, store) = (empty(), store());
    let draft = sample(1, "new\n");
    assert_eq!(store.write(&mut fs, &draft), Ok(()));
    let session = Session {
        tabs: vec![
            SessionTab::File(p("/home/b \"q\".md")),
            SessionTab::Draft(draft.id),
        ],
        front: Some(1),
    };
    assert_eq!(store.write_session(&mut fs, &session), Ok(()));
    let reading = store.read(&fs);
    assert_eq!(reading.drafts, std::slice::from_ref(&draft));
    assert_eq!(reading.session, Some(session));
    assert!(reading.refused.is_empty());
    assert!(
        snapshot(&fs, &p("/state"))
            .iter()
            .all(|(p, _)| !p.contains("alder-save"))
    );
    assert_eq!(store.remove(&mut fs, draft.id), Ok(()));
    assert_eq!(store.remove(&mut fs, draft.id), Ok(()));
    assert!(store.read(&fs).drafts.is_empty());
}

/// ED2's foundation: an update cut anywhere leaves the old text or the new one.
#[test]
fn ed2_a_draft_update_cut_after_every_effect_is_old_or_new() {
    let store = store();
    let mut base = empty();
    assert_eq!(store.write(&mut base, &sample(1, "old text")), Ok(()));
    for cut in 0.. {
        let mut fs = base.clone();
        fs.cut_after(base.effects_applied() + cut);
        let done = store.write(&mut fs, &sample(1, "new text")).is_ok();
        fs.clear_fault();
        let read = store.read(&fs);
        assert!(read.refused.is_empty(), "cut {cut}: {:?}", read.refused);
        let text = &read.drafts[0].text;
        assert!(
            text == "old text" || text == "new text",
            "cut {cut}: {text}"
        );
        // The next write after the restart sweeps what the cut left.
        assert_eq!(store.write(&mut fs, &sample(1, "after")), Ok(()));
        assert_eq!(store.read(&fs).drafts[0].text, "after");
        assert!(
            snapshot(&fs, &p("/state"))
                .iter()
                .all(|(p, _)| !p.contains("alder-save"))
        );
        if done {
            break;
        }
    }
}

#[test]
fn ed3_an_older_build_leaves_a_newer_draft_and_session_untouched() {
    let (mut fs, store) = (empty(), store());
    assert_eq!(store.write(&mut fs, &sample(1, "kept")), Ok(()));
    assert_eq!(store.write(&mut fs, &sample(2, "mine")), Ok(()));
    let dir = store.of(DraftId::new(1)).unwrap_or_else(|_| p("/"));
    let toml = dir.join(&Name::new("draft.toml").unwrap_or_else(|_| panic!()));
    for (path, bytes) in [
        (&toml, &b"version = 2\nshape = 'other'\n"[..]),
        (&p("/state/session.toml"), &b"version = 9\n"[..]),
    ] {
        let _ = fs.remove(path);
        assert!(
            fs.write(path, bytes, alder_fileops::WriteMode::CreateNew)
                .is_ok()
        );
    }
    let before = snapshot(&fs, &p("/state"));
    let reading = store.read(&fs);
    assert_eq!(reading.newer(), 1);
    assert_eq!(reading.session_refused, Some(Refusal::Newer(9)));
    assert_eq!(reading.drafts.len(), 1);
    assert_eq!(snapshot(&fs, &p("/state")), before);
    // Writing over it or removing it is refused too.
    assert!(store.write(&mut fs, &sample(1, "no")).is_err());
    assert!(store.remove(&mut fs, DraftId::new(1)).is_err());
    assert_eq!(store.write_session(&mut fs, &Session::default()), Ok(()));
    assert_eq!(snapshot(&fs, &p("/state")), before);
}

#[test]
fn ed3_a_newer_key_is_ignored() {
    let toml = format!("{}future = [1, 2]\n", render(&sample(1, "")));
    // The added line lands in the last table; unknown there or at the top, it is ignored.
    assert!(parse(DraftId::new(1), toml.as_bytes(), b"t".to_vec(), None).is_ok());
}

/// Bytes near the real shape, so the parser is reached and not only TOML's first error.
fn shaped() -> impl Strategy<Value = Vec<u8>> {
    let line = prop_oneof![
        Just("version = 1\n".to_owned()),
        Just("[loaded]\n".to_owned()),
        Just("[[tab]]\n".to_owned()),
        (
            "(version|path|untitled|reason|encoding|line_ending|changed|size|mtime|sha256|front|draft|tab|loaded)",
            "([0-9]{1,30}|-1|true|\"utf-8\"|\"lf\"|\"manual\"|\"/a\"|\"..\"|\"é{32}\"|\\[\\[\\[1\\]\\]\\])"
        )
            .prop_map(|(k, v)| format!("{k} = {v}\n")),
    ];
    prop_oneof![
        proptest::collection::vec(any::<u8>(), 0..200),
        proptest::collection::vec(line, 0..20).prop_map(|l| l.concat().into_bytes()),
    ]
}

proptest! {
    #[test]
    fn ed3_drafts_read_anything(
        files in proptest::collection::vec(
            (0..3u8, prop_oneof![Just("draft.toml"), Just("text"), Just("base"), Just("junk")], shaped()),
            0..8,
        ),
        session in shaped(),
    ) {
        let mut build = MemFs::build()
            .folder("/state")
            .folder("/state/drafts")
            .folder("/state/drafts/not-a-draft")
            .file("/state/session.toml", FileSpec::bytes(session));
        let mut seen = Vec::new();
        for n in 0..3u8 {
            build = build.folder(&format!("/state/drafts/{}", DraftId::new(n.into())));
        }
        for (n, name, bytes) in files {
            if !seen.contains(&(n, name)) {
                seen.push((n, name));
                let path = format!("/state/drafts/{}/{name}", DraftId::new(n.into()));
                build = build.file(&path, FileSpec::bytes(bytes));
            }
        }
        let fs = build.finish();
        prop_assert!(fs.is_ok());
        let Ok(fs) = fs else { return Ok(()) };
        let before = (fs.effects_applied(), snapshot(&fs, &p("/state")));
        let reading = store().read(&fs);
        // Every folder is either understood or refused with a reason, and nothing changed.
        prop_assert_eq!(reading.drafts.len() + reading.refused.len(), 4);
        prop_assert_eq!((fs.effects_applied(), snapshot(&fs, &p("/state"))), before);
    }
}
