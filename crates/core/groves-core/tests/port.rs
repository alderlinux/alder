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
