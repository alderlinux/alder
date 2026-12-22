use proptest::prelude::*;
use proptest::test_runner::{Config, TestError, TestRunner};

use crate::*;

fn caller() -> Caller {
    Caller {
        bus_name: ":1.7".to_owned(),
        uid: Some(1000),
        pid: Some(123),
    }
}

fn yes() -> FakeAuthority {
    FakeAuthority::saying(Verdict::Yes)
}

fn grant<A: Action>() -> Granted<A> {
    authorise::<A>(&mut yes(), &caller(), "test").unwrap()
}

fn service(tree: MemTree) -> Service<MemTree, MemProcesses, FakeAuthority, MemJournal> {
    Service::new(tree, MemProcesses::new(999), yes(), MemJournal::default())
}

fn mode_meta() -> Meta {
    Meta {
        uid: 1000,
        gid: 100,
        mode: 0o600,
        label: Some(b"system_u:object_r:etc_t:s0".to_vec()),
    }
}

// ---- AD1 -------------------------------------------------------------------------------------

/// The rule, written again without sharing code with `admit`.
fn oracle(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("/etc/") else {
        return false;
    };
    !path.contains('\0')
        && !rest.is_empty()
        && rest
            .split('/')
            .all(|c| !c.is_empty() && c != "." && c != "..")
}

fn path_text() -> impl Strategy<Value = String> {
    prop_oneof![
        // Shaped like a path below /etc, with the awkward components common.
        (
            prop_oneof![
                Just("/etc/"),
                Just("/etc"),
                Just("/etcx/"),
                Just("etc/"),
                Just("/")
            ],
            proptest::collection::vec(
                prop_oneof![
                    Just("a"),
                    Just("."),
                    Just(".."),
                    Just(""),
                    Just("a\0"),
                    Just("etc"),
                    Just("...")
                ],
                0..5
            ),
            prop_oneof![Just(""), Just("/")],
        )
            .prop_map(|(p, c, t)| format!("{p}{}{t}", c.join("/"))),
        noise(),
    ]
}

fn noise() -> impl Strategy<Value = String> {
    // Slashes, dots, a name, `etc` and the odd NUL, so the awkward cases are the common ones.
    proptest::collection::vec(
        prop_oneof![
            Just("/".to_owned()),
            Just("etc".to_owned()),
            Just(".".to_owned()),
            Just("..".to_owned()),
            Just("hosts".to_owned()),
            Just("\0".to_owned()),
            Just("etcetera".to_owned()),
            "[a-z.]{0,3}",
        ],
        0..10,
    )
    .prop_map(|v| v.concat())
}

/// Runs the AD1 property against `f`; `Err` with a counter-example if `f` breaks it.
fn ad1_holds(f: impl Fn(&str) -> bool) -> Result<(), String> {
    let mut runner = TestRunner::new(Config {
        cases: 4000,
        ..Config::default()
    });
    runner
        .run(&path_text(), |p| {
            prop_assert_eq!(f(&p), oracle(&p), "path {:?}", p);
            Ok(())
        })
        .map_err(|e| match e {
            TestError::Fail(r, v) => format!("{r}: {v:?}"),
            TestError::Abort(r) => r.to_string(),
        })
}

#[test]
fn ad1_only_below_etc() {
    assert_eq!(ad1_holds(|p| admit(p).is_ok()), Ok(()));
}

/// The same rule but for `..`: `/etc/../usr` is let in.
fn mutant_admits_dotdot(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("/etc/") else {
        return false;
    };
    !path.contains('\0') && !rest.is_empty() && rest.split('/').all(|c| !c.is_empty() && c != ".")
}

#[test]
fn ad1_the_property_catches_a_mutant_that_admits_dotdot() {
    assert!(mutant_admits_dotdot("/etc/../usr"));
    assert!(ad1_holds(mutant_admits_dotdot).is_err());
}

#[test]
fn ad1_named_cases() {
    for good in ["/etc/hosts", "/etc/a/b/c.conf", "/etc/.hidden", "/etc/a..b"] {
        assert!(admit(good).is_ok(), "{good}");
    }
    for (bad, why) in [
        ("/etc", Refusal::BadPath),
        ("/etc/", Refusal::BadPath),
        ("/etc//hosts", Refusal::BadPath),
        ("/etc/./hosts", Refusal::BadPath),
        ("/etc/../usr/x", Refusal::BadPath),
        ("etc/hosts", Refusal::BadPath),
        ("", Refusal::BadPath),
        ("/etc/ho\0sts", Refusal::BadPath),
        ("/etc/hosts/", Refusal::BadPath),
        ("/usr/lib/x", Refusal::OutsideEtc),
        ("/etcetera/x", Refusal::OutsideEtc),
        ("/", Refusal::BadPath),
    ] {
        assert_eq!(admit(bad).unwrap_err(), why, "{bad:?}");
    }
    let p = admit("/etc/a/b.conf").unwrap();
    assert_eq!(p.display(), "/etc/a/b.conf");
    assert_eq!(p.parent().unwrap().display(), "/etc/a");
    assert!(admit("/etc/hosts").unwrap().parent().is_none());
}

proptest! {
    #[test]
    fn ad1_admit_is_total_and_round_trips(text in "(?s).{0,60}") {
        if let Ok(p) = admit(&text) {
            prop_assert_eq!(p.display(), text);
        }
    }
}

// ---- AD2 -------------------------------------------------------------------------------------

#[test]
fn ad2_no_link_followed() {
    // /etc/a/b/c.conf, with a link planted in turn at each depth, for a replace and a create.
    for depth in 0..3 {
        for existing in [true, false] {
            let mut t = MemTree::new();
            t.insert(&["a"], Node::Folder);
            t.insert(&["a", "b"], Node::Folder);
            let planted: &[&str] = match depth {
                0 => &["a"],
                1 => &["a", "b"],
                _ => &["a", "b", "c.conf"],
            };
            t.insert(planted, Node::Link("/usr/lib/other".to_owned()));
            if existing && depth < 2 {
                // Below the link there would be a file (the link hides it).
                t.file(&["a", "b", "c.conf"], b"old", Meta::created());
            }
            let before = t.nodes().clone();
            let mut s = service(t);
            let expected = if existing && depth < 2 {
                Hash::of(b"old").as_str().to_owned()
            } else {
                String::new()
            };
            let r = s.write_file(&caller(), "/etc/a/b/c.conf", &expected, b"new");
            assert_eq!(
                r,
                Err(AdminError::Refused(Refusal::IsALink)),
                "depth {depth} existing {existing}"
            );
            assert_eq!(s.tree.nodes(), &before, "a link was written through");
            assert_eq!(s.tree.temp_files(), 0);
        }
    }
}

// ---- AD3 -------------------------------------------------------------------------------------

#[test]
fn ad3_nothing_without_authority() {
    for authority in [
        FakeAuthority::saying(Verdict::No),
        FakeAuthority::failing(AdminError::Failed),
    ] {
        let mut procs = MemProcesses::new(999);
        procs.add(500, 77, "thing", false);
        let mut s = Service::new(
            tree_with_hosts(b"x"),
            procs,
            authority,
            MemJournal::default(),
        );
        let w = s.write_file(&caller(), "/etc/hosts", Hash::of(b"x").as_str(), b"y");
        let p = s.signal_process(&caller(), 500, 77, "kill");
        assert!(matches!(
            w,
            Err(AdminError::NotAuthorized | AdminError::Failed)
        ));
        assert!(matches!(
            p,
            Err(AdminError::NotAuthorized | AdminError::Failed)
        ));
        assert_eq!(s.tree.calls(), 0, "the tree was touched before a yes");
        assert!(s.procs.opened().is_empty() && s.procs.sent().is_empty());
        assert!(holds(s.tree.node(&["hosts"]), b"x"));
    }
}

fn tree_with_hosts(bytes: &[u8]) -> MemTree {
    let mut t = MemTree::new();
    t.file(
        &["hosts"],
        bytes,
        Meta {
            uid: 0,
            gid: 0,
            mode: 0o644,
            label: Some(b"etc_t".to_vec()),
        },
    );
    t
}

fn holds(node: Option<&Node>, bytes: &[u8]) -> bool {
    matches!(node, Some(Node::File { bytes: b, .. }) if b == bytes)
}

#[test]
fn polkit_is_asked_each_time_and_names_the_file_or_process() {
    let mut procs = MemProcesses::new(999);
    procs.add(500, 77, "packagekitd", false);
    let mut s = Service::new(tree_with_hosts(b"x"), procs, yes(), MemJournal::default());
    let h1 = s
        .write_file(&caller(), "/etc/hosts", Hash::of(b"x").as_str(), b"y")
        .unwrap();
    s.write_file(&caller(), "/etc/hosts", &h1, b"z").unwrap();
    s.signal_process(&caller(), 500, 77, "terminate").unwrap();
    let asked = s.authority.asked();
    assert_eq!(asked.len(), 3);
    assert_eq!(
        asked[0],
        (
            "dev.alderlinux.admin.write-file".to_owned(),
            "Save /etc/hosts".to_owned()
        )
    );
    assert_eq!(asked[1].0, "dev.alderlinux.admin.write-file");
    assert_eq!(
        asked[2],
        (
            "dev.alderlinux.admin.end-process".to_owned(),
            "End packagekitd".to_owned()
        )
    );
}

#[test]
fn a_dialog_message_cannot_carry_control_characters() {
    assert_eq!(display_safe("a\nb\u{1b}[0m"), "a b [0m");
    assert_eq!(display_safe(&"x".repeat(500)).len(), 120);
}

// ---- AD4 -------------------------------------------------------------------------------------

#[test]
fn ad4_stale_is_refused() {
    let wrong = Hash::of(b"not it");
    for expected in [wrong.as_str(), "", "short", &"A".repeat(64)] {
        let t = tree_with_hosts(b"real");
        let before = t.nodes().clone();
        let mut s = service(t);
        let r = s.write_file(&caller(), "/etc/hosts", expected, b"new");
        assert_eq!(r, Err(AdminError::Changed), "{expected:?}");
        assert_eq!(s.tree.nodes(), &before);
    }
    // A hash for a file that is not there.
    let mut s = service(MemTree::new());
    assert_eq!(
        s.write_file(&caller(), "/etc/gone", Hash::of(b"x").as_str(), b"new"),
        Err(AdminError::Changed)
    );
    assert!(s.tree.nodes().is_empty());
}

#[test]
fn a_file_that_is_not_a_file_is_refused() {
    let mut t = MemTree::new();
    t.insert(&["dir"], Node::Folder);
    t.insert(&["sock"], Node::Special);
    let before = t.nodes().clone();
    let mut s = service(t);
    for p in ["/etc/dir", "/etc/sock"] {
        assert_eq!(
            s.write_file(&caller(), p, "", b"x"),
            Err(AdminError::Refused(Refusal::NotAFile))
        );
    }
    assert_eq!(s.tree.nodes(), &before);
}

#[test]
fn the_write_keeps_owner_group_mode_and_label_and_a_new_file_is_root_0644() {
    let mut t = MemTree::new();
    t.file(&["app.conf"], b"old", mode_meta());
    let mut s = service(t);
    let h = s
        .write_file(
            &caller(),
            "/etc/app.conf",
            Hash::of(b"old").as_str(),
            b"new",
        )
        .unwrap();
    assert_eq!(h, Hash::of(b"new").as_str());
    assert!(matches!(
        s.tree.node(&["app.conf"]),
        Some(Node::File { bytes, meta, .. }) if bytes == b"new" && *meta == mode_meta()
    ));
    s.write_file(&caller(), "/etc/fresh.conf", "", b"hello")
        .unwrap();
    assert!(matches!(
        s.tree.node(&["fresh.conf"]),
        Some(Node::File { meta, .. }) if *meta == Meta { uid: 0, gid: 0, mode: 0o644, label: None }
    ));
    assert_eq!(s.tree.temp_files(), 0);
}

// ---- size ------------------------------------------------------------------------------------

struct Counting {
    served: usize,
}
impl std::io::Read for Counting {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.served += buf.len();
        buf.fill(7);
        Ok(buf.len())
    }
}

#[test]
fn at_most_8_mib_are_read_from_the_descriptor() {
    let mut endless = Counting { served: 0 };
    assert_eq!(
        read_bounded(&mut endless),
        Err(AdminError::Refused(Refusal::TooLarge))
    );
    assert!(
        endless.served <= MAX_BYTES + 1 + 64 * 1024,
        "read {} bytes",
        endless.served
    );
    let exact = vec![1u8; MAX_BYTES];
    assert_eq!(
        read_bounded(&mut exact.as_slice()).unwrap().len(),
        MAX_BYTES
    );
    let over = vec![1u8; MAX_BYTES + 1];
    assert_eq!(
        read_bounded(&mut over.as_slice()),
        Err(AdminError::Refused(Refusal::TooLarge))
    );
}

#[test]
fn too_large_content_and_too_large_files_are_refused() {
    let mut s = service(MemTree::new());
    let big = vec![0u8; MAX_BYTES + 1];
    assert_eq!(
        s.write_file(&caller(), "/etc/big", "", &big),
        Err(AdminError::Refused(Refusal::TooLarge))
    );
    assert_eq!(s.tree.calls(), 0);
    let mut t = MemTree::new();
    t.file(&["huge"], &big, Meta::created());
    let mut s = service(t);
    assert_eq!(
        s.write_file(&caller(), "/etc/huge", Hash::of(&big).as_str(), b"x"),
        Err(AdminError::Refused(Refusal::TooLarge))
    );
}

// ---- AD5 -------------------------------------------------------------------------------------

fn key(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| (*s).to_owned()).collect()
}

/// After a cut at any call, the target is the old node or the new one (old owner and mode).
fn old_or_new(
    start: &MemTree,
    path: &[&str],
    expected: &str,
    new: &[u8],
    tamper: impl Fn(&mut MemTree) -> MemTree,
) -> Result<usize, String> {
    let path_text = format!("/etc/{}", path.join("/"));
    let old = start.nodes().get(&key(path)).cloned();
    let new_meta = match &old {
        Some(Node::File { meta, .. }) => meta.clone(),
        _ => Meta::created(),
    };
    for n in 0..60 {
        let mut t = tamper(&mut start.clone());
        t.cut_after(n);
        let g = grant::<WriteFile>();
        let r = write_file(
            &mut t,
            &g,
            &admit(&path_text).unwrap(),
            &Expected::parse(expected).unwrap(),
            new,
        );
        let crashed = t.after_crash();
        let at = crashed.get(&key(path));
        let is_old = at == old.as_ref();
        let is_new =
            matches!(at, Some(Node::File { bytes, meta, .. }) if bytes == new && *meta == new_meta);
        if !is_old && !is_new {
            return Err(format!("cut after {n}: target is {at:?}"));
        }
        // Nothing else changed, except one new folder.
        for (k, v) in start.nodes() {
            if k != &key(path) && crashed.get(k) != Some(v) {
                return Err(format!("cut after {n}: {k:?} changed"));
            }
        }
        if r.is_ok() {
            if !is_new {
                return Err(format!("cut after {n}: Ok but the target is not new"));
            }
            return Ok(n);
        }
    }
    Err("never finished".to_owned())
}

#[test]
fn ad5_old_or_new() {
    let mut replace = MemTree::new();
    replace.file(&["hosts"], b"old bytes", mode_meta());
    replace.insert(&["other"], Node::Folder);
    let h = Hash::of(b"old bytes");
    assert!(
        old_or_new(&replace, &["hosts"], h.as_str(), b"new bytes", |t| t
            .clone())
        .unwrap()
            > 5
    );

    let mut create = MemTree::new();
    create.insert(&["d"], Node::Folder);
    assert!(old_or_new(&create, &["d", "new.conf"], "", b"fresh", |t| t.clone()).unwrap() >= 5);

    // One missing folder is made, and the file is old (absent) or new.
    let create_in_new_folder = MemTree::new();
    assert!(
        old_or_new(
            &create_in_new_folder,
            &["x.d", "override.conf"],
            "",
            b"o",
            |t| t.clone()
        )
        .is_ok()
    );
}

#[test]
fn ad5_the_property_catches_writing_in_place() {
    // A mutant that rewrites the target in place, as a naive `fs::write` does: it empties the
    // target (renames an empty file over it), then fills it. The check must see the cut between.
    let mut t = MemTree::new();
    t.file(&["hosts"], b"old bytes", mode_meta());
    let mut caught = false;
    for n in 0..8 {
        let mut m = t.clone();
        m.cut_after(n);
        // The in-place sequence as effects: truncate (a rename of an empty temp over the target),
        // then write the data into the target.
        let g = grant::<WriteFile>();
        let p = admit("/etc/hosts").unwrap();
        let mut ok = true;
        ok &= m.stat(&g, &p).is_ok();
        let temp = m.create_temp(&g, &p, &mode_meta());
        ok &= temp.is_ok();
        if let Ok(temp) = temp {
            ok &= m.sync_temp(&g, temp).is_ok();
            ok &= m.rename_temp(&g, temp, &p).is_ok(); // the file is now empty
            let temp2 = m.create_temp(&g, &p, &mode_meta());
            if let Ok(t2) = temp2 {
                ok &= m.write_temp(&g, t2, b"new bytes").is_ok();
                ok &= m.sync_temp(&g, t2).is_ok();
                ok &= m.rename_temp(&g, t2, &p).is_ok();
            }
        }
        let _ = ok;
        let crashed = m.after_crash();
        let at = crashed.get(&key(&["hosts"]));
        let old = matches!(at, Some(Node::File { bytes, .. }) if bytes == b"old bytes");
        let new = matches!(at, Some(Node::File { bytes, .. }) if bytes == b"new bytes");
        if !old && !new {
            caught = true;
        }
    }
    assert!(caught, "the old-or-new check cannot see an in-place write");
}

#[test]
fn ad5_the_property_catches_a_rename_before_the_sync() {
    // Rename first, sync after: cut in between, the renamed file's data was never made durable.
    let mut t = MemTree::new();
    t.file(&["hosts"], b"old bytes", mode_meta());
    let mut caught = false;
    for n in 0..8 {
        let mut m = t.clone();
        m.cut_after(n);
        let g = grant::<WriteFile>();
        let p = admit("/etc/hosts").unwrap();
        if let Ok(temp) = m.create_temp(&g, &p, &mode_meta()) {
            let _ = m.write_temp(&g, temp, b"new bytes");
            let _ = m.rename_temp(&g, temp, &p);
        }
        let crashed = m.after_crash();
        let at = crashed.get(&key(&["hosts"]));
        let old = matches!(at, Some(Node::File { bytes, .. }) if bytes == b"old bytes");
        let new = matches!(at, Some(Node::File { bytes, .. }) if bytes == b"new bytes");
        caught |= !old && !new;
    }
    assert!(caught);
}

// ---- no delete, one folder -------------------------------------------------------------------

proptest! {
    #[test]
    fn writes_create_and_replace_but_never_delete(
        calls in proptest::collection::vec((0usize..4, 0usize..3, "[a-c]{0,3}", any::<bool>()), 1..25)
    ) {
        let pool = ["/etc/a", "/etc/b.d/c", "/etc/b.d/d", "/etc/e.d/f/g"];
        let mut s = service(MemTree::new());
        let mut known: Vec<(usize, Hash)> = Vec::new();
        for (p, _, body, stale) in calls {
            let before: Vec<Vec<String>> = s.tree.nodes().keys().cloned().collect();
            let expected = match known.iter().rev().find(|(i, _)| *i == p) {
                Some((_, h)) if !stale => h.as_str().to_owned(),
                _ => String::new(),
            };
            if let Ok(h) = s.write_file(&caller(), pool[p], &expected, body.as_bytes()) {
                known.retain(|(i, _)| *i != p);
                known.push((p, Hash::parse(&h).unwrap()));
            }
            for k in &before {
                prop_assert!(s.tree.nodes().contains_key(k), "{k:?} was deleted");
            }
            let grown = s.tree.nodes().len().saturating_sub(before.len());
            prop_assert!(grown <= 2, "a file and at most one folder");
            prop_assert_eq!(s.tree.temp_files(), 0);
        }
    }
}

#[test]
fn only_one_missing_folder_is_made() {
    let mut s = service(MemTree::new());
    assert_eq!(
        s.write_file(&caller(), "/etc/x.d/y.d/z.conf", "", b"1"),
        Err(AdminError::Refused(Refusal::BadPath))
    );
    assert!(s.tree.nodes().is_empty());
    s.write_file(&caller(), "/etc/x.d/z.conf", "", b"1")
        .unwrap();
    assert!(matches!(s.tree.node(&["x.d"]), Some(Node::Folder)));
}

// ---- AD6 -------------------------------------------------------------------------------------

fn procs_service() -> Service<MemTree, MemProcesses, FakeAuthority, MemJournal> {
    let mut p = MemProcesses::new(999);
    p.add(1, 1, "init", false);
    p.add(2, 2, "kthreadd", true);
    p.add(500, 77, "thing", false);
    p.add(999, 5, "alder-admind", false);
    Service::new(MemTree::new(), p, yes(), MemJournal::default())
}

#[test]
fn ad6_one_process_only() {
    let mut s = procs_service();
    // The process named: signalled once, through the handle.
    assert_eq!(s.signal_process(&caller(), 500, 77, "terminate"), Ok(true));
    assert_eq!(s.procs.sent(), &[(500, SignalKind::Terminate)]);
    // Never pid 0, pid 1, a kernel thread or the helper: refused, before anyone is asked.
    for (pid, start) in [(0, 0), (1, 1), (2, 2), (999, 5)] {
        assert_eq!(
            s.signal_process(&caller(), pid, start, "kill"),
            Err(AdminError::Refused(Refusal::ProtectedProcess)),
            "pid {pid}"
        );
    }
    assert_eq!(s.authority.asked().len(), 1);
    assert_eq!(s.procs.sent().len(), 1);
    // A reused pid (another start time) is another process: nothing is sent, nobody is asked.
    assert_eq!(s.signal_process(&caller(), 500, 78, "kill"), Ok(false));
    assert_eq!(s.signal_process(&caller(), 4000, 1, "kill"), Ok(false));
    assert_eq!(s.authority.asked().len(), 1);
    assert_eq!(s.procs.sent().len(), 1);
    // Reused between the look and the open: the start time read through the handle gives it away.
    let mut s = procs_service();
    s.procs.reuse_after_info(500, 9000);
    assert_eq!(s.signal_process(&caller(), 500, 77, "kill"), Ok(false));
    assert!(s.procs.opened().contains(&500));
    assert!(s.procs.sent().is_empty(), "a reused pid was signalled");
    // Only two signals exist.
    assert_eq!(
        s.signal_process(&caller(), 500, 9000, "hup"),
        Err(AdminError::Refused(Refusal::BadSignal))
    );
}

// ---- the journal and the port ----------------------------------------------------------------

#[test]
fn every_call_is_journalled_with_hashes_and_never_the_bytes() {
    let mut s = service(tree_with_hosts(b"old"));
    s.write_file(
        &caller(),
        "/etc/hosts",
        Hash::of(b"old").as_str(),
        b"secret-content",
    )
    .unwrap();
    s.write_file(&caller(), "/usr/x", "", b"secret-content")
        .unwrap_err();
    s.signal_process(&caller(), 4000, 1, "kill").unwrap();
    assert_eq!(s.journal.0.len(), 3);
    match &s.journal.0[0] {
        Event::Write {
            before,
            after,
            outcome,
            path,
            ..
        } => {
            assert_eq!(before.as_ref().unwrap(), &Hash::of(b"old"));
            assert_eq!(after.as_ref().unwrap(), &Hash::of(b"secret-content"));
            assert_eq!((outcome.as_str(), path.as_str()), ("ok", "/etc/hosts"));
        }
        other => panic!("{other:?}"),
    }
    let text = format!("{:?}", s.journal.0);
    assert!(!text.contains("secret-content"));
    assert!(text.contains("refused: outside-etc"));
}

#[test]
fn the_fake_admin_conforms() {
    let cell = std::cell::RefCell::new(FakeAdmin::allowing());
    struct Shared<'a>(&'a std::cell::RefCell<FakeAdmin>);
    impl Admin for Shared<'_> {
        fn write_file(&mut self, p: &str, e: &str, c: &[u8]) -> Result<String, AdminError> {
            self.0.borrow_mut().write_file(p, e, c)
        }
        fn signal(&mut self, pid: u32, s: u64, k: SignalKind) -> Result<bool, AdminError> {
            self.0.borrow_mut().signal(pid, s, k)
        }
    }
    let read = |name: &str| {
        let harness = cell.borrow();
        match harness.service.tree.node(&["alder-conformance", name]) {
            Some(Node::File { bytes, .. }) => Some(bytes.clone()),
            _ => None,
        }
    };
    assert_eq!(conformance::admin(&mut Shared(&cell), read), Ok(()));
}

#[test]
fn refusal_codes_round_trip_through_a_message() {
    for r in [
        Refusal::OutsideEtc,
        Refusal::BadPath,
        Refusal::IsALink,
        Refusal::NotAFile,
        Refusal::TooLarge,
        Refusal::ProtectedProcess,
        Refusal::BadSignal,
    ] {
        assert_eq!(
            Refusal::from_message(&format!("{}: detail", r.code())),
            Some(r)
        );
    }
    assert_eq!(Refusal::from_message("nonsense"), None);
}

#[test]
fn hashes_are_sha256_in_lower_hex() {
    assert_eq!(
        Hash::of(b"").as_str(),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert!(Hash::parse(&"A".repeat(64)).is_none());
    assert!(Hash::parse(&"a".repeat(63)).is_none());
    assert_eq!(Expected::parse(""), Some(Expected::Absent));
}

#[test]
fn stat_is_read_by_the_last_bracket_and_never_panics() {
    let line = "7 (a) b (c)) S 1 1 1 0 -1 4194560 0 0 0 0 5 6 0 0 20 0 1 0 999 1 1 1\n";
    let info = parse_stat(line).unwrap();
    assert_eq!(
        (info.name.as_str(), info.start, info.kernel_thread),
        ("a) b (c)", 999, false)
    );
    let kthread = "2 (kthreadd) S 0 0 0 0 -1 2097216 0 0 0 0 0 0 0 0 20 0 1 0 5 0 0 0\n";
    assert!(parse_stat(kthread).unwrap().kernel_thread);
    assert!(
        parse_stat("").is_none() && parse_stat(") (").is_none() && parse_stat("1 (x) S").is_none()
    );
}

proptest! {
    #[test]
    fn parse_stat_is_total(text in "(?s).{0,200}") {
        let _ = parse_stat(&text);
    }
}
