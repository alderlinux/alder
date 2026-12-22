//! The port's conformance against its fake, and `locate` (claim P9).

use groves_core::conformance;
use groves_core::fake::FakeGroves;
use groves_core::location::{from_inside, inside, locate, Location, Roots};
use groves_core::port::{Change, GroveState, Groves, PortError, Row};
use groves_kernel::GroveName;
use proptest::prelude::*;
use std::path::{Path, PathBuf};

fn row(name: &str, image: &str, state: &str, is_default: bool) -> Row {
    Row {
        name: name.into(),
        image: image.into(),
        state: state.into(),
        updates: -1,
        is_default,
    }
}

fn fake() -> FakeGroves {
    FakeGroves::new(
        "/home/u/Groves",
        &[
            row(
                "rust",
                "registry.fedoraproject.org/fedora-toolbox:45",
                "running",
                true,
            ),
            row("go", "docker.io/library/ubuntu:24.04", "stopped", false),
        ],
    )
}

fn name(s: &str) -> GroveName {
    GroveName::parse(s).expect("a valid name")
}

#[test]
fn the_fake_passes_the_conformance_suite() {
    let g = fake();
    assert_eq!(
        conformance::universal(&g, Path::new("/home/u/Groves")),
        Ok(())
    );
    assert_eq!(conformance::lifecycle(&g, &name("go")), Ok(()));
}

#[test]
fn an_empty_fake_passes_too() {
    let g = FakeGroves::new("/home/u/Groves", &[]);
    assert_eq!(
        conformance::universal(&g, Path::new("/home/u/Groves")),
        Ok(())
    );
}

#[test]
fn rows_become_groves_with_a_tile_and_a_home() {
    let list = fake().list().expect("list");
    let rust = list.first().expect("a grove");
    assert_eq!(rust.monogram, 'R');
    assert_eq!(rust.home, PathBuf::from("/home/u/Groves/rust"));
    assert_eq!(rust.updates, None);
    assert_eq!(rust.state, GroveState::Running);
    assert_eq!(
        fake().default_grove().expect("default").map(|g| g.name),
        Some(name("rust"))
    );
}

#[test]
fn a_new_state_word_is_carried_not_rejected() {
    assert_eq!(
        GroveState::parse("hibernating"),
        GroveState::Other("hibernating".into())
    );
    assert_eq!(GroveState::parse("image-missing").word(), "image-missing");
}

#[test]
fn faults_and_changes_are_scripted() {
    let g = fake();
    g.fail_next(PortError::Unavailable("no bus".into()));
    assert!(matches!(g.list(), Err(PortError::Unavailable(_))));
    assert!(g.list().is_ok(), "a scripted fault happens once");

    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = std::rc::Rc::clone(&seen);
    let sub = g.watch(Box::new(move |c| sink.borrow_mut().push(c.clone())));
    g.open_terminal(&name("go")).expect("open");
    g.remove(&name("go"));
    assert_eq!(g.terminals_opened(), [name("go")]);
    assert_eq!(seen.borrow().last(), Some(&Change::Removed(name("go"))));
    drop(sub);
}

fn roots() -> Roots {
    Roots {
        home: "/home/u".into(),
        groves: "/home/u/Groves".into(),
    }
}

/// An independent model of what P9 says, over segment lists.
fn model_grove(segments: &[&str]) -> Option<(String, Vec<String>)> {
    let mut stack: Vec<&str> = Vec::new();
    for s in segments {
        match *s {
            "." => {}
            ".." => {
                stack.pop();
            }
            other => stack.push(other),
        }
    }
    match stack.as_slice() {
        ["home", "u", "Groves", n, rest @ ..] if GroveName::parse(n).is_ok() => Some((
            (*n).to_owned(),
            rest.iter().map(|s| (*s).to_owned()).collect(),
        )),
        _ => None,
    }
}

proptest! {
    // P3b inside_round_trips: the path inside a grove reads back as the same location, for every
    // location in a grove; and a path from inside is never a host location of another realm.
    #[test]
    fn p3b_inside_round_trips(
        segs in proptest::collection::vec(
            prop::sample::select(vec!["home", "u", "Groves", "a", "rust", "x_y", "a-b", "..", ".", "media"]),
            0..9,
        ),
        pick in prop::sample::select(vec!["a", "rust", "a-b"]),
    ) {
        let path: PathBuf = std::iter::once("/").chain(segs.iter().copied()).collect();
        let l = locate(&path, &roots());
        if let Location::Grove { name, .. } = &l {
            let inside_path = inside(&l, &roots());
            prop_assert!(inside_path.is_some());
            let back = from_inside(name, &inside_path.unwrap_or_default(), &roots());
            prop_assert_eq!(back, l.clone());
        }
        // Whatever a grove names, the answer is that grove's folder or the system realm.
        let g = GroveName::parse(pick).expect("valid");
        match from_inside(&g, &path, &roots()) {
            Location::Grove { name, .. } => prop_assert_eq!(name, g),
            Location::System => {}
            other => prop_assert!(false, "{other:?}"),
        }
    }

    // P9: a path under <root>/<name> is in that grove, and no other path is.
    #[test]
    fn p9_a_path_is_in_a_grove_exactly_when_it_is_under_one(
        segs in proptest::collection::vec(
            prop::sample::select(vec![
                "home", "u", "Groves", "a", "rust", "A", "x_y", "a-b", "-a", "..", ".", "media", "run",
            ]),
            0..9,
        )
    ) {
        let path: PathBuf = std::iter::once("/").chain(segs.iter().copied()).collect();
        let got = locate(&path, &roots());
        match model_grove(&segs) {
            Some((n, rest)) => {
                prop_assert_eq!(got.grove().map(GroveName::as_str), Some(n.as_str()));
                if let Location::Grove { path, .. } = got {
                    prop_assert_eq!(path, rest.iter().collect::<PathBuf>());
                }
            }
            None => prop_assert!(got.grove().is_none()),
        }
    }

    // Total: any text is a path, and the answer never contains dots.
    #[test]
    fn locate_is_total_and_its_paths_are_clean(text in ".{0,60}") {
        let got = locate(Path::new(&text), &roots());
        for s in got.segments() {
            prop_assert!(s != "." && s != "..");
        }
    }

    // Every grove's home is in that grove, with nothing below it.
    #[test]
    fn a_groves_own_home_is_in_it(n in "[a-z0-9]([a-z0-9-]{0,10}[a-z0-9])?") {
        let home = Path::new("/home/u/Groves").join(&n);
        prop_assert_eq!(
            locate(&home, &roots()),
            Location::Grove { name: name(&n), path: PathBuf::new() }
        );
    }
}

#[test]
fn an_absent_service_is_unavailable_everywhere_and_requests_are_recorded() {
    let g = FakeGroves::unavailable();
    assert!(matches!(g.list(), Err(PortError::Unavailable(_))));
    assert!(matches!(
        g.start(&name("go")),
        Err(PortError::Unavailable(_))
    ));
    assert_eq!(
        g.requests(),
        [groves_core::fake::Request::Start(name("go"))]
    );
    assert_eq!(
        PortError::Unavailable("x".into()).to_string(),
        "Groves is not available: x"
    );
}

mod resources {
    use super::*;
    use groves_core::port::{ContainerCgroup, GroveResources, MilliCores, Resources};
    use std::cell::RefCell;
    use std::num::NonZeroU64;
    use std::rc::Rc;

    #[test]
    fn gr1_the_fake_passes_the_resources_conformance() {
        assert_eq!(conformance::resources(&fake()), Ok(()));
        assert_eq!(
            conformance::resources(&FakeGroves::new("/home/u/Groves", &[])),
            Ok(())
        );
    }

    #[test]
    fn gr2_only_a_running_grove_has_a_cgroup_and_the_rows_follow_list() {
        let g = fake();
        let rows = g.resources().expect("rows");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, name("rust"));
        assert!(rows[0].cgroup.is_some());
        assert_eq!(rows[1].name, name("go"));
        assert!(rows[1].cgroup.is_none());
        g.start(&name("go")).expect("start");
        assert!(g.resources().expect("rows")[1].cgroup.is_some());
        g.remove(&name("rust"));
        let rows = g.resources().expect("rows");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, name("go"));
    }

    /// GR5: a change of cgroup or limits is announced with the new row; nothing else is.
    #[test]
    fn gr5_a_change_of_cgroup_or_limits_is_announced_with_the_new_row() {
        let g = fake();
        let seen: Rc<RefCell<Vec<Resources>>> = Rc::default();
        let sink = Rc::clone(&seen);
        let sub = g.watch_resources(Box::new(move |r| sink.borrow_mut().push(r.clone())));

        g.start(&name("go")).expect("start");
        assert_eq!(seen.borrow().len(), 1);
        assert!(seen.borrow()[0].cgroup.is_some());

        // The same state again changes nothing.
        g.set_state(&name("go"), GroveState::Running, None);
        assert_eq!(seen.borrow().len(), 1);

        g.set_limits(&name("go"), MilliCores::new(6000), NonZeroU64::new(8 << 30));
        assert_eq!(seen.borrow().len(), 2);
        let last = seen.borrow()[1].clone();
        assert_eq!(last.cpu_limit.map(MilliCores::get), Some(6000));
        assert_eq!(last.memory_limit.map(NonZeroU64::get), Some(8 << 30));

        g.stop(&name("go")).expect("stop");
        assert_eq!(seen.borrow().len(), 3);
        assert!(seen.borrow()[2].cgroup.is_none());

        drop(sub);
        g.start(&name("go")).expect("start");
        assert_eq!(
            seen.borrow().len(),
            3,
            "a dropped subscription hears nothing"
        );
    }

    #[test]
    fn an_absent_service_is_unavailable() {
        assert!(matches!(
            FakeGroves::unavailable().resources(),
            Err(PortError::Unavailable(_))
        ));
    }

    #[test]
    fn gr4_the_wire_says_none_as_empty_and_zero() {
        let r = Resources::from_wire("rust", "", 0, 0).expect("row");
        assert!(r.cgroup.is_none() && r.cpu_limit.is_none() && r.memory_limit.is_none());
        assert_eq!(r.to_wire(), ("rust".to_owned(), String::new(), 0, 0));
        let r = Resources::from_wire("rust", "/a/b.scope", 1500, 1 << 30).expect("row");
        assert_eq!(
            r.to_wire(),
            ("rust".to_owned(), "/a/b.scope".to_owned(), 1500, 1 << 30)
        );
        assert!(Resources::from_wire("Not A Name", "", 0, 0).is_err());
        assert!(Resources::from_wire("rust", "relative/path", 0, 0).is_err());
    }

    proptest! {
        /// GR2, the parser: a path is accepted exactly when it is absolute, has no empty segment
        /// and no NUL; and what is accepted reads back as it was given.
        #[test]
        fn gr2_a_cgroup_is_absolute_with_no_empty_segment(text in "[a-z/.\\x00-]{0,24}") {
            let expected = text.strip_prefix('/').is_some_and(|rest| {
                !rest.is_empty() && !text.contains('\0') && rest.split('/').all(|s| !s.is_empty())
            });
            match ContainerCgroup::parse(&text) {
                Ok(c) => {
                    prop_assert!(expected);
                    prop_assert_eq!(c.as_str(), text.as_str());
                }
                Err(_) => prop_assert!(!expected),
            }
        }

        /// Zero is no limit; anything else is a limit that reads back.
        #[test]
        fn gr4_a_limit_of_zero_is_none_and_the_rest_round_trip(cpu in any::<u32>(), mem in any::<u64>()) {
            let r = Resources::from_wire("rust", "", cpu, mem).expect("row");
            prop_assert_eq!(r.cpu_limit.is_none(), cpu == 0);
            prop_assert_eq!(r.memory_limit.is_none(), mem == 0);
            let wire = r.to_wire();
            prop_assert_eq!((wire.2, wire.3), (cpu, mem));
        }
    }
}
