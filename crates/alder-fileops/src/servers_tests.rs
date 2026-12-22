//! Network places (#783): addresses, the fake network and F17.

use std::collections::BTreeMap;
use std::time::Duration;

use proptest::prelude::*;

use crate::devices::Secret;
use crate::servers::{CONNECT_TIMEOUT, ConnectError, ConnectId, Credentials, Keep, Scheme, Trust};
use crate::{
    AddressError, FsError, MemFs, Path, ServerAddress, ServerEvent, ServerKind, ServerSpec,
    Servers, Tree,
};

fn a(text: &str) -> ServerAddress {
    ServerAddress::parse(text).unwrap()
}

fn creds(user: &str, password: &str) -> Credentials {
    Credentials {
        user: user.to_owned(),
        domain: None,
        password: Secret::new(password),
    }
}

#[test]
fn the_five_forms_of_the_dialog_parse() {
    for (text, scheme) in [
        ("smb://nas.local/Photos", Scheme::Smb),
        ("sftp://pi.local/home/rowan/backups", Scheme::Sftp),
        ("https://cloud.example.org/remote.php/dav", Scheme::Https),
        ("nfs://nas.local/export", Scheme::Nfs),
        ("ftp://files.example.org", Scheme::Ftp),
    ] {
        let address = a(text);
        assert_eq!(address.scheme(), scheme, "{text}");
    }
    assert_eq!(a("SMB://NAS.Local").to_string(), "smb://nas.local/");
    let full = a("sftp://rowan@pi.local:2222/x");
    assert_eq!(full.user(), Some("rowan"));
    assert_eq!(full.port(), Some(2222));
    assert_eq!(full.redacted(), "sftp://pi.local:2222/x");
    assert_eq!(Scheme::ALL.len(), 5);
}

#[test]
fn anything_else_says_which_part_is_wrong() {
    let cases = [
        ("", AddressError::Empty),
        ("nas.local/Photos", AddressError::NoScheme),
        (
            "http://nas.local",
            AddressError::UnknownScheme("http".to_owned()),
        ),
        (
            "afp://nas.local",
            AddressError::UnknownScheme("afp".to_owned()),
        ),
        ("smb://", AddressError::NoHost),
        ("smb:///share", AddressError::NoHost),
        ("smb://na s.local", AddressError::BadHost),
        ("smb://nas.local:0", AddressError::BadPort),
        ("smb://nas.local:99999", AddressError::BadPort),
        ("sftp://rowan:hunter2@pi.local", AddressError::HasPassword),
        ("smb://nas.local/a\nb", AddressError::BadCharacter),
    ];
    for (text, want) in cases {
        assert_eq!(ServerAddress::parse(text), Err(want), "{text:?}");
    }
}

fn fixture() -> MemFs {
    MemFs::build()
        .server(
            ServerSpec::new("NAS", "smb://nas.local")
                .unwrap()
                .found()
                .file("Photos/a.jpg", crate::FileSpec::text("a")),
        )
        .server(
            ServerSpec::new("Pi", "sftp://pi.local")
                .unwrap()
                .requires("rowan", "pw"),
        )
        .server(
            ServerSpec::new("Key", "sftp://key.local")
                .unwrap()
                .requires("rowan", "pw")
                .vouched_by(crate::TrustKind::HostKey, "SHA256:one"),
        )
        .server(ServerSpec::new("Old", "ftp://old.local").unwrap().offline())
        .server(
            ServerSpec::new("Nope", "nfs://nope.local")
                .unwrap()
                .refusing(),
        )
        .server(
            ServerSpec::new("Odd", "https://odd.local")
                .unwrap()
                .not_supported(),
        )
        .finish()
        .unwrap()
}

fn terminal(events: &[ServerEvent], id: ConnectId) -> Vec<ServerEvent> {
    events
        .iter()
        .filter(|e| {
            matches!(e, ServerEvent::Connected { id: i, .. } | ServerEvent::Failed { id: i, .. } if *i == id)
        })
        .cloned()
        .collect()
}

#[test]
fn refused_and_unsupported_are_answered_at_once_and_say_so() {
    let mut fs = fixture();
    let feed = fs.subscribe().unwrap();
    let nope = fs.connect(&a("nfs://nope.local/x"), false).unwrap();
    let odd = fs.connect(&a("https://odd.local/x"), false).unwrap();
    let events = feed.drain();
    assert!(matches!(
        terminal(&events, nope).as_slice(),
        [ServerEvent::Failed {
            error: ConnectError::Refused,
            ..
        }]
    ));
    assert!(matches!(
        terminal(&events, odd).as_slice(),
        [ServerEvent::Failed {
            error: ConnectError::NotSupported,
            ..
        }]
    ));
}

#[test]
fn a_kept_password_connects_next_time_without_asking() {
    let mut fs = fixture();
    let feed = fs.subscribe().unwrap();
    let pi = a("sftp://pi.local/home");
    let id = fs.connect(&pi, false).unwrap();
    fs.answer(id, creds("rowan", "pw"), Keep::Forever).unwrap();
    let place = match terminal(&feed.drain(), id).as_slice() {
        [ServerEvent::Connected { place, .. }] => place.clone(),
        other => panic!("{other:?}"),
    };
    fs.disconnect(&place).unwrap();
    feed.drain();
    let id = fs.connect(&pi, false).unwrap();
    let events = feed.drain();
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, ServerEvent::NeedsCredentials { .. }))
    );
    assert!(matches!(
        terminal(&events, id).as_slice(),
        [ServerEvent::Connected { .. }]
    ));
    // Forgetting drops what was kept.
    fs.disconnect(&place).unwrap();
    fs.forget(&pi).unwrap();
    feed.drain();
    fs.connect(&pi, false).unwrap();
    assert!(
        feed.drain()
            .iter()
            .any(|e| matches!(e, ServerEvent::NeedsCredentials { .. }))
    );
}

#[test]
fn the_page_lists_connected_found_and_bookmarked_servers() {
    let mut fs = fixture();
    fs.bookmark(&a("ftp://old.local")).unwrap();
    let id = fs.connect(&a("smb://nas.local/Photos"), false).unwrap();
    let rows = fs.servers().unwrap();
    let kinds: Vec<(&str, bool, bool)> = rows
        .iter()
        .map(|r| {
            let k = match r.kind {
                ServerKind::Connected { .. } => "connected",
                ServerKind::Found => "found",
                ServerKind::Bookmarked => "bookmarked",
            };
            (k, r.bookmarked, r.reachable)
        })
        .collect();
    assert_eq!(
        kinds,
        [("connected", false, true), ("bookmarked", true, false)]
    );
    let _ = id;
    let nas = fs.servers().unwrap().remove(0);
    let ServerKind::Connected { place } = nas.kind else {
        panic!()
    };
    assert_eq!(
        fs.read(
            &place
                .join(&crate::Name::new("Photos").unwrap())
                .join(&crate::Name::new("a.jpg").unwrap())
        )
        .unwrap(),
        b"a"
    );
    // Disconnected, the NAS is found again, and gone when discovery says so.
    fs.disconnect(&place).unwrap();
    assert!(
        fs.servers()
            .unwrap()
            .iter()
            .any(|r| r.kind == ServerKind::Found)
    );
    fs.announce_gone(&a("smb://nas.local"));
    assert!(
        !fs.servers()
            .unwrap()
            .iter()
            .any(|r| r.kind == ServerKind::Found)
    );
}

#[test]
fn a_lost_place_keeps_its_files_and_refuses_every_call() {
    let mut fs = fixture();
    let feed = fs.subscribe().unwrap();
    let id = fs.connect(&a("smb://nas.local/Photos"), false).unwrap();
    let ServerEvent::Connected { place, .. } = terminal(&feed.drain(), id).remove(0) else {
        panic!()
    };
    let photo = place.join(&crate::Name::new("Photos").unwrap());
    fs.drop_connection(&place).unwrap();
    for result in [
        fs.list(&photo).map(|_| ()),
        fs.stat(&photo).map(|_| ()),
        fs.read(&photo).map(|_| ()),
        fs.create_folder(&photo.join(&crate::Name::new("n").unwrap()))
            .map(|_| ()),
    ] {
        assert_eq!(result, Err(FsError::Disconnected(place.clone())));
    }
    // A place that is not lost is unaffected.
    assert!(fs.list(&Path::root()).is_ok());
    let again = fs.reconnect(&place).unwrap();
    assert!(matches!(
        terminal(&feed.drain(), again).as_slice(),
        [ServerEvent::Connected { .. }]
    ));
    assert!(fs.list(&photo).is_ok());
}

#[derive(Clone, Debug)]
enum Act {
    Connect(u8),
    Answer(bool),
    Trust(u8),
    Cancel,
    Advance(u32),
    Drop,
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        (0..6u8).prop_map(Act::Connect),
        (0..3u8).prop_map(Act::Trust),
        any::<bool>().prop_map(Act::Answer),
        Just(Act::Cancel),
        (0..30_000u32).prop_map(Act::Advance),
        Just(Act::Drop),
    ]
}

const SERVERS: [&str; 6] = [
    "smb://nas.local/x",
    "sftp://pi.local/x",
    "sftp://key.local/x",
    "ftp://old.local/x",
    "nfs://nope.local/x",
    "https://odd.local/x",
];

proptest! {
    /// F17: every connect ends in exactly one `Connected` or `Failed` (`Cancelled` is a `Failed`),
    /// a server that does not answer ends as `Unreachable` and never earlier than the timeout nor
    /// later than it, by the fake's clock, and wrong credentials are never `Unreachable`.
    #[test]
    fn f17_a_connection_ends(acts in proptest::collection::vec(act(), 0..40)) {
        let mut fs = fixture();
        let feed = fs.subscribe().unwrap();
        let mut started: BTreeMap<ConnectId, (Duration, bool)> = BTreeMap::new();
        let mut asking: Vec<ConnectId> = Vec::new();
        let mut trusting: Vec<ConnectId> = Vec::new();
        let mut ends: BTreeMap<ConnectId, Vec<ServerEvent>> = BTreeMap::new();
        let mut places: Vec<Path> = Vec::new();
        for act in acts {
            match act {
                Act::Connect(i) => {
                    let text = SERVERS[usize::from(i) % SERVERS.len()];
                    let silent = text.contains("old.local");
                    let id = fs.connect(&a(text), false).unwrap();
                    started.insert(id, (fs.net_now(), silent));
                }
                Act::Answer(right) => {
                    if let Some(id) = asking.first().copied() {
                        let c = if right { creds("rowan", "pw") } else { creds("rowan", "bad") };
                        let _ = fs.answer(id, c, Keep::Never);
                    }
                }
                Act::Trust(n) => {
                    if let Some(id) = trusting.first().copied() {
                        let answer = match n {
                            0 => Trust::Once,
                            1 => Trust::Always,
                            _ => Trust::No,
                        };
                        let _ = fs.trust(id, answer);
                    }
                }
                Act::Cancel => {
                    if let Some(id) = asking.first().or(trusting.first()).copied() {
                        let _ = fs.cancel(id);
                    }
                }
                Act::Advance(ms) => fs.advance(Duration::from_millis(u64::from(ms))),
                Act::Drop => {
                    if let Some(place) = places.first() {
                        let _ = fs.drop_connection(place);
                    }
                }
            }
            for event in feed.drain() {
                match &event {
                    ServerEvent::NeedsCredentials { id, again, .. } => {
                        if !again {
                            asking.push(*id);
                        }
                    }
                    ServerEvent::NeedsTrust { id, .. } => trusting.push(*id),
                    ServerEvent::Connected { id, place } => {
                        places.push(place.clone());
                        ends.entry(*id).or_default().push(event.clone());
                    }
                    ServerEvent::Failed { id, error } => {
                        if let ConnectError::Unreachable { after, .. } = error {
                            prop_assert!(*after <= CONNECT_TIMEOUT);
                            let (at, silent) = started[id];
                            prop_assert!(silent, "only a silent server is unreachable");
                            prop_assert!(fs.net_now() >= at + CONNECT_TIMEOUT, "not before the timeout");
                        }
                        ends.entry(*id).or_default().push(event.clone());
                    }
                    ServerEvent::Found(_) | ServerEvent::Gone(_) | ServerEvent::Disconnected { .. } | ServerEvent::Lost { .. } => {}
                }
            }
            asking.retain(|id| !ends.contains_key(id));
            // A question is asked once; it is answered or the connect ends.
            trusting.retain(|id| !ends.contains_key(id) && fs.trust_waiting(*id));
            // Within the timeout: no silent connect is still open past it.
            for (id, (at, silent)) in &started {
                if *silent && fs.net_now() >= *at + CONNECT_TIMEOUT {
                    prop_assert!(ends.contains_key(id), "a silent server was still trying past 20 seconds");
                }
            }
        }
        // The caller ends what it left open; then every connect has exactly one end.
        for id in asking.iter().chain(trusting.iter()).copied().collect::<Vec<_>>() {
            let _ = fs.cancel(id);
        }
        fs.advance(CONNECT_TIMEOUT.saturating_mul(2));
        for event in feed.drain() {
            if let ServerEvent::Connected { id, .. } | ServerEvent::Failed { id, .. } = &event {
                ends.entry(*id).or_default().push(event.clone());
            }
        }
        for id in started.keys() {
            prop_assert_eq!(ends.get(id).map_or(0, Vec::len), 1, "connect {} must end exactly once", id.get());
        }
    }
}
