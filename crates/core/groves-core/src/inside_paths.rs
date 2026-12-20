//! Paths seen from inside a grove, mapped to the host from the grove's own configuration
//! (#1074; claims P3b and TM7).
//!
//! A grove with its own home bind-mounts `<groves>/<name>` onto itself, and with Projects shared
//! it then mounts the host's `~/Projects` over `<groves>/<name>/Projects`
//! (`spec::container_spec`). Inside the grove that path is the shared directory. On the host the
//! same path is the grove's own `Projects` directory, an empty "shadow" the mount hides. A path
//! printed inside the grove therefore cannot be turned into a host path by its text alone:
//! [`from_inside`](crate::location::from_inside) is only right for a grove whose Projects is not
//! shared.
//!
//! This module is the contract that is right in every case. It reads no filesystem and follows
//! no link: it maps lexically, from the grove's [`Definition`], which is the authority for what
//! was mounted, and answers [`Seen::Unavailable`] rather than guess:
//!
//! - the grove is not in the definitions the caller holds, or the session's name does not match
//!   the definition with its identity (a rename, a reset, a grove another session left behind);
//! - the roots do not agree with the specification's layout (`<groves>` is `<home>/Groves`);
//! - on the way out ([`present_inside`]), a host location the grove does not see at that place:
//!   the shadow directory, another realm, another grove.
//!
//! A symbolic link is not followed, so a link inside the grove that points elsewhere is a limit
//! of every lexical answer (the same as P3b), not something this module can decide.

use crate::definition::Definition;
use crate::location::{locate, Location, Roots};
use groves_kernel::{GroveId, GroveName};
use std::path::{Component, Path, PathBuf};

/// The grove a session says it is in: what the caller learned from the session's own environment
/// (`CONTAINER_ID`, the labels), not from the path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// The grove's identity.
    pub id: GroveId,
    /// The grove's name as the session knows it.
    pub name: GroveName,
}

/// What a path named from inside a grove is, for the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// The same file, on the host, in this realm. Under shared Projects it is
    /// [`Location::Home`] (`Projects/...`), never the grove's shadow.
    Host(Location),
    /// A path of the grove's own filesystem (its `/usr`, a relative path): not a host path.
    Own,
    /// The mapping is not known, so no path is offered.
    Unavailable(Unavailable),
}

/// Why a mapping is not offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable {
    /// No definition has the session's identity.
    UnknownGrove,
    /// The definition with the session's identity has another name: the session is stale.
    StaleGrove,
    /// The roots do not match the layout the container specification mounts.
    RootsDisagree,
    /// The grove does not see this host location at that place.
    NotVisible,
}

fn parts(path: &Path) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    let mut absolute = false;
    for c in path.components() {
        match c {
            Component::RootDir => absolute = true,
            Component::Prefix(_) => return None,
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(s) => out.push(s.to_string_lossy().into_owned()),
        }
    }
    absolute.then_some(out)
}

/// Whether a path, relative to a grove's home, is at or under the shared `Projects` mount.
/// Whole components only: `Projects2` and `projects` are not.
fn in_projects(rel: &Path) -> bool {
    rel.components().next() == Some(Component::Normal("Projects".as_ref()))
}

fn layout_agrees(roots: &Roots) -> bool {
    roots.groves == roots.home.join("Groves")
}

fn authority<'a>(
    session: &Session,
    definitions: &'a [Definition],
) -> Result<&'a Definition, Unavailable> {
    let def = definitions
        .iter()
        .find(|d| d.id == session.id)
        .ok_or(Unavailable::UnknownGrove)?;
    if def.name == session.name {
        Ok(def)
    } else {
        Err(Unavailable::StaleGrove)
    }
}

/// What `path`, named by a process in `session`'s grove, is on the host.
///
/// With its own home and Projects shared, a path at or under `<groves>/<name>/Projects` is
/// [`Location::Home`] `Projects/...`: the shared directory, where the shadow is not. With its own
/// home and Projects not shared it is [`Location::Grove`]. A grove that shares the host's home
/// mounts only its folder here, so only that is mapped. Everything else is [`Seen::Own`]. Total.
#[must_use]
pub fn resolve_inside(
    session: &Session,
    definitions: &[Definition],
    path: &Path,
    roots: &Roots,
) -> Seen {
    let def = match authority(session, definitions) {
        Ok(d) => d,
        Err(e) => return Seen::Unavailable(e),
    };
    if !layout_agrees(roots) {
        return Seen::Unavailable(Unavailable::RootsDisagree);
    }
    let Some(host_parts) = parts(path) else {
        return Seen::Own;
    };
    let clean: PathBuf = std::iter::once("/".to_owned()).chain(host_parts).collect();
    match locate(&clean, roots) {
        Location::Grove { name, path: below } if name == def.name => {
            if def.options.own_home && def.options.share_projects && in_projects(&below) {
                Seen::Host(Location::Home { path: below })
            } else {
                Seen::Host(Location::Grove { name, path: below })
            }
        }
        Location::Grove { .. }
        | Location::Home { .. }
        | Location::Device { .. }
        | Location::Network { .. }
        | Location::System => Seen::Own,
    }
}

/// The path a process in `session`'s grove uses for a host `location`: the inverse of
/// [`resolve_inside`], for pasting or opening in the grove.
///
/// # Errors
///
/// [`Unavailable`] when the grove does not see the location at a path this crate can state: the
/// grove's own shadow `Projects` directory under shared Projects (the grove sees the shared one
/// there), every location outside the grove's folder and the shared `~/Projects`, another
/// grove's folder, an unknown or stale session.
pub fn present_inside(
    session: &Session,
    definitions: &[Definition],
    location: &Location,
    roots: &Roots,
) -> Result<PathBuf, Unavailable> {
    let def = authority(session, definitions)?;
    if !layout_agrees(roots) {
        return Err(Unavailable::RootsDisagree);
    }
    let shared = def.options.own_home && def.options.share_projects;
    match location {
        Location::Grove { name, path } if *name == def.name && !(shared && in_projects(path)) => {
            Ok(roots.groves.join(name.as_str()).join(path))
        }
        Location::Home { path } if shared && in_projects(path) => {
            Ok(roots.groves.join(def.name.as_str()).join(path))
        }
        Location::Grove { .. }
        | Location::Home { .. }
        | Location::Device { .. }
        | Location::Network { .. }
        | Location::System => Err(Unavailable::NotVisible),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curated::CURATED;
    use crate::definition::Options;
    use crate::spec::{container_spec, HostContext};
    use crate::wire::KeepId;
    use std::collections::BTreeMap;

    fn roots() -> Roots {
        Roots {
            home: "/home/u".into(),
            groves: "/home/u/Groves".into(),
        }
    }

    fn host() -> HostContext {
        HostContext {
            user_name: "u".into(),
            uid: 1000,
            gid: 1000,
            home: "/home/u".into(),
            shell: "bash".into(),
            scripts_dir: "/scripts".into(),
            runtime_dir: None,
            root_dirs: None,
            net_files: Vec::new(),
            var_home: None,
            crun: true,
            selinux_sys: false,
            keep_id: KeepId::Sized,
        }
    }

    fn def(name: &str, id: &str, own_home: bool, share_projects: bool) -> Definition {
        Definition {
            id: GroveId::parse(id).expect("id"),
            name: GroveName::parse(name).expect("name"),
            image: groves_kernel::ImageRef::parse(CURATED[1].image).expect("image"),
            options: Options {
                own_home,
                share_projects,
                ..Options::default()
            },
            adopted: false,
        }
    }

    fn session(d: &Definition) -> Session {
        Session {
            id: d.id.clone(),
            name: d.name.clone(),
        }
    }

    /// The host's files: distinct contents at the shared directory and at the shadow.
    fn host_files() -> BTreeMap<&'static str, &'static str> {
        BTreeMap::from([
            ("/home/u/Projects/a.txt", "shared"),
            ("/home/u/Groves/rust/Projects/a.txt", "shadow"),
            ("/home/u/Groves/rust/Projects2/a.txt", "similar"),
            ("/home/u/Groves/rust/src/a.txt", "grove"),
            ("/home/u/Documents/a.txt", "documents"),
        ])
    }

    /// What a process in the grove reads at `inside`, by applying the container specification's
    /// own bind mounts (longest destination wins, as the kernel does) to the host's files.
    fn read_inside(d: &Definition, inside: &str) -> Option<&'static str> {
        let clean = parts(Path::new(inside))?;
        let inside = &format!("/{}", clean.join("/"));
        let spec = container_spec(d, &host());
        let best = spec
            .mounts
            .iter()
            .filter(|m| m.destination != "/dev/ptmx")
            .filter(|m| {
                let dest = m.destination.trim_end_matches('/');
                inside == dest || inside.starts_with(&format!("{dest}/"))
            })
            .max_by_key(|m| m.destination.len())?;
        let dest = best.destination.trim_end_matches('/');
        let source = best.source.trim_end_matches('/');
        host_files()
            .get(format!("{source}{}", &inside[dest.len()..]).as_str())
            .copied()
    }

    /// What the host reads at a resolved location.
    fn read_host(location: &Location) -> Option<&'static str> {
        let text = crate::location::path_text(
            location,
            &roots(),
            &crate::location::Place::Host,
            crate::location::PathForm::Absolute,
        )?;
        host_files().get(text.as_str()).copied()
    }

    const ID: &str = "abcd";

    #[test]
    fn shared_projects_resolves_to_the_shared_directory_not_the_shadow() {
        let d = def("rust", ID, true, true);
        let seen = resolve_inside(
            &session(&d),
            std::slice::from_ref(&d),
            Path::new("/home/u/Groves/rust/Projects/a.txt"),
            &roots(),
        );
        assert_eq!(
            seen,
            Seen::Host(Location::Home {
                path: "Projects/a.txt".into()
            })
        );
    }

    #[test]
    fn the_file_a_consumer_gets_is_the_file_the_grove_read() {
        // The guarantee of #1074, over every shape of the grove's options and a spread of paths:
        // whenever a location is offered, the host reads the very file the grove read there.
        let paths = [
            "/home/u/Groves/rust/Projects/a.txt",
            "/home/u/Groves/rust/Projects/../Projects/a.txt",
            "/home/u/Groves/rust/Projects2/a.txt",
            "/home/u/Groves/rust/src/a.txt",
            "/home/u/Groves/rust/Projects",
            "/home/u/Projects/a.txt",
            "/home/u/Documents/a.txt",
            "/usr/bin/env",
        ];
        for (own, share) in [(true, true), (true, false), (false, true), (false, false)] {
            let d = def("rust", ID, own, share);
            for p in paths {
                let read = read_inside(&d, p);
                match resolve_inside(
                    &session(&d),
                    std::slice::from_ref(&d),
                    Path::new(p),
                    &roots(),
                ) {
                    Seen::Host(l) => {
                        assert_eq!(read_host(&l), read, "own={own} share={share} {p}");
                    }
                    Seen::Own | Seen::Unavailable(_) => {}
                }
            }
        }
        // The mutant that maps by text (the old `from_inside`) is wrong exactly here.
        let d = def("rust", ID, true, true);
        let by_text = crate::location::from_inside(
            &d.name,
            Path::new("/home/u/Groves/rust/Projects/a.txt"),
            &roots(),
        );
        assert_eq!(
            read_inside(&d, "/home/u/Groves/rust/Projects/a.txt"),
            Some("shared")
        );
        assert_eq!(read_host(&by_text), Some("shadow"));
    }

    #[test]
    fn unshared_projects_and_a_shared_home_are_the_groves_own() {
        for (own, share) in [(true, false), (false, true), (false, false)] {
            let d = def("rust", ID, own, share);
            let seen = resolve_inside(
                &session(&d),
                std::slice::from_ref(&d),
                Path::new("/home/u/Groves/rust/Projects/a.txt"),
                &roots(),
            );
            assert_eq!(
                seen,
                Seen::Host(Location::Grove {
                    name: d.name.clone(),
                    path: "Projects/a.txt".into()
                }),
                "own={own} share={share}"
            );
        }
    }

    #[test]
    fn similar_names_are_not_projects() {
        let d = def("rust", ID, true, true);
        for rel in [
            "Projects2/a",
            "projects/a",
            "Projects.bak/a",
            "src/Projects/a",
        ] {
            let p = Path::new("/home/u/Groves/rust").join(rel);
            assert!(
                matches!(
                    resolve_inside(&session(&d), std::slice::from_ref(&d), &p, &roots()),
                    Seen::Host(Location::Grove { .. })
                ),
                "{rel}"
            );
        }
    }

    #[test]
    fn dots_cannot_slip_a_path_across() {
        let d = def("rust", ID, true, true);
        let p = Path::new("/home/u/Groves/rust/src/../Projects/a.txt");
        assert_eq!(
            resolve_inside(&session(&d), std::slice::from_ref(&d), p, &roots()),
            Seen::Host(Location::Home {
                path: "Projects/a.txt".into()
            })
        );
        let out = Path::new("/home/u/Groves/rust/../go/x");
        assert_eq!(
            resolve_inside(&session(&d), std::slice::from_ref(&d), out, &roots()),
            Seen::Own
        );
    }

    #[test]
    fn unknown_and_stale_sessions_are_unavailable() {
        let d = def("rust", ID, true, true);
        let p = Path::new("/home/u/Groves/rust/Projects/a.txt");
        assert_eq!(
            resolve_inside(&session(&d), &[], p, &roots()),
            Seen::Unavailable(Unavailable::UnknownGrove)
        );
        let other = def("go", "ef01", true, true);
        assert_eq!(
            resolve_inside(&session(&d), &[other], p, &roots()),
            Seen::Unavailable(Unavailable::UnknownGrove)
        );
        // Same identity, renamed since the session began.
        let renamed = def("rust2", ID, true, true);
        assert_eq!(
            resolve_inside(&session(&d), &[renamed], p, &roots()),
            Seen::Unavailable(Unavailable::StaleGrove)
        );
    }

    #[test]
    fn roots_that_do_not_match_the_layout_are_unavailable() {
        let d = def("rust", ID, true, true);
        let odd = Roots {
            home: "/home/u".into(),
            groves: "/srv/groves".into(),
        };
        let p = Path::new("/srv/groves/rust/Projects/a.txt");
        assert_eq!(
            resolve_inside(&session(&d), std::slice::from_ref(&d), p, &odd),
            Seen::Unavailable(Unavailable::RootsDisagree)
        );
        assert_eq!(
            present_inside(
                &session(&d),
                std::slice::from_ref(&d),
                &Location::System,
                &odd
            ),
            Err(Unavailable::RootsDisagree)
        );
    }

    #[test]
    fn presenting_is_the_inverse_and_refuses_the_shadow() {
        let d = def("rust", ID, true, true);
        let ds = std::slice::from_ref(&d);
        let s = session(&d);
        let shared = Location::Home {
            path: "Projects/a.txt".into(),
        };
        let shadow = Location::Grove {
            name: d.name.clone(),
            path: "Projects/a.txt".into(),
        };
        let own = Location::Grove {
            name: d.name.clone(),
            path: "src/a.txt".into(),
        };
        let inside = present_inside(&s, ds, &shared, &roots()).expect("shared is visible");
        assert_eq!(inside, Path::new("/home/u/Groves/rust/Projects/a.txt"));
        assert_eq!(
            resolve_inside(&s, ds, &inside, &roots()),
            Seen::Host(shared.clone())
        );
        assert_eq!(
            present_inside(&s, ds, &shadow, &roots()),
            Err(Unavailable::NotVisible)
        );
        let src = present_inside(&s, ds, &own, &roots()).expect("own folder");
        assert_eq!(resolve_inside(&s, ds, &src, &roots()), Seen::Host(own));
        for l in [
            Location::Home {
                path: "Documents/a.txt".into(),
            },
            Location::System,
            Location::Grove {
                name: GroveName::parse("go").expect("name"),
                path: "x".into(),
            },
        ] {
            assert_eq!(
                present_inside(&s, ds, &l, &roots()),
                Err(Unavailable::NotVisible),
                "{l:?}"
            );
        }
        // Without sharing, the home's Projects is not visible and the grove's own is.
        let d2 = def("rust", ID, true, false);
        assert_eq!(
            present_inside(&session(&d2), std::slice::from_ref(&d2), &shared, &roots()),
            Err(Unavailable::NotVisible)
        );
        assert!(
            present_inside(&session(&d2), std::slice::from_ref(&d2), &shadow, &roots()).is_ok()
        );
    }
}
