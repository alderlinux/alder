//! `Location`: the realm a path is in, computed once from the path and the
//! places that matter (claim P9).
//!
//! Every app that shows a path shows it through this type, so
//! `~/Groves/rust/src` reads "rust › src" with the grove's chip everywhere.
//! [`locate`] is a total function of its two arguments: it reads no
//! filesystem, follows no link and cannot fail. A path with `.` and `..`
//! components is first resolved lexically (a `..` at the root stays at the
//! root); a relative path belongs to no realm and is [`Location::System`].

use groves_kernel::GroveName;
use std::path::{Component, Path, PathBuf};

/// The places `locate` compares a path with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Roots {
    /// The user's home directory.
    pub home: PathBuf,
    /// The directory holding every grove's home: `~/Groves`.
    pub groves: PathBuf,
}

/// Where a path is. The path inside the realm is relative to the realm's
/// own root and never contains `.` or `..`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    /// A grove's home, `<groves>/<name>`, whatever the grove's state.
    Grove {
        /// The grove.
        name: GroveName,
        /// The path below its home.
        path: PathBuf,
    },
    /// Somewhere under the user's home, outside every grove.
    Home {
        /// The path below the home directory.
        path: PathBuf,
    },
    /// A removable or mounted device: `/run/media/<user>/<label>`, `/media`
    /// or `/mnt`.
    Device {
        /// The mount's directory name (the label).
        label: String,
        /// The path below the mount.
        path: PathBuf,
    },
    /// A network place the desktop mounted: `/run/user/<uid>/gvfs/<mount>`.
    Network {
        /// The mount's directory name (for example `sftp:host=example.org`).
        mount: String,
        /// The path below the mount.
        path: PathBuf,
    },
    /// Everything else: the system's own files, and any relative path.
    System,
}

impl Location {
    /// The words a path bar shows, outermost first: the grove's name, or
    /// `Home`, the device's label, the network mount, then each component.
    /// [`Location::System`] has no breadcrumb of its own: the caller shows
    /// the path.
    #[must_use]
    pub fn segments(&self) -> Vec<String> {
        let (head, path): (String, &PathBuf) = match self {
            Self::Grove { name, path } => (name.as_str().to_owned(), path),
            Self::Home { path } => ("Home".to_owned(), path),
            Self::Device { label, path } => (label.clone(), path),
            Self::Network { mount, path } => (mount.clone(), path),
            Self::System => return Vec::new(),
        };
        let mut out = vec![head];
        out.extend(path.components().filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            Component::Prefix(_)
            | Component::RootDir
            | Component::CurDir
            | Component::ParentDir => None,
        }));
        out
    }

    /// The grove this path is in, if any.
    #[must_use]
    pub fn grove(&self) -> Option<&GroveName> {
        match self {
            Self::Grove { name, .. } => Some(name),
            Self::Home { .. } | Self::Device { .. } | Self::Network { .. } | Self::System => None,
        }
    }
}

/// Resolve `.` and `..` lexically. `None` for a path that is not absolute.
fn normalise(path: &Path) -> Option<Vec<String>> {
    let mut parts: Vec<String> = Vec::new();
    let mut absolute = false;
    for c in path.components() {
        match c {
            Component::RootDir => absolute = true,
            Component::Prefix(_) => return None,
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
        }
    }
    absolute.then_some(parts)
}

fn rest(parts: &[String], skip: usize) -> PathBuf {
    parts.iter().skip(skip).collect()
}

fn under<'a>(parts: &'a [String], base: &[String]) -> Option<&'a [String]> {
    if base.is_empty() || !parts.starts_with(base) {
        return None;
    }
    parts.get(base.len()..)
}

/// Which realm `path` is in. Total; property-tested (claim P9): a path
/// under `<groves>/<name>`, for a valid grove name, is in that grove, and no
/// other path is.
///
/// Order, first match wins: a grove's home, a network mount, a device, the
/// user's home, the system. A grove therefore wins over the home it sits in.
#[must_use]
pub fn locate(path: &Path, roots: &Roots) -> Location {
    let Some(parts) = normalise(path) else {
        return Location::System;
    };
    let groves = normalise(&roots.groves).unwrap_or_default();
    if let Some(tail) = under(&parts, &groves) {
        if let Some(name) = tail.first().and_then(|n| GroveName::parse(n).ok()) {
            return Location::Grove {
                name,
                path: rest(tail, 1),
            };
        }
    }
    // /run/user/<uid>/gvfs/<mount>/...
    if let [run, user, _uid, gvfs, mount, ..] = parts.as_slice() {
        if run == "run" && user == "user" && gvfs == "gvfs" {
            return Location::Network {
                mount: mount.clone(),
                path: rest(&parts, 5),
            };
        }
    }
    // /run/media/<user>/<label>/...
    if let [run, media, _user, label, ..] = parts.as_slice() {
        if run == "run" && media == "media" {
            return Location::Device {
                label: label.clone(),
                path: rest(&parts, 4),
            };
        }
    }
    // /media/<label>/... and /mnt/<label>/...
    if let [top, label, ..] = parts.as_slice() {
        if top == "media" || top == "mnt" {
            return Location::Device {
                label: label.clone(),
                path: rest(&parts, 2),
            };
        }
    }
    let home = normalise(&roots.home).unwrap_or_default();
    if let Some(tail) = under(&parts, &home) {
        return Location::Home {
            path: rest(tail, 0),
        };
    }
    Location::System
}

/// Who is looking at a path: the host, or a process inside a grove.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A process on the host.
    Host,
    /// A process inside this grove.
    Grove(GroveName),
}

/// How [`path_text`] writes the home directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathForm {
    /// The whole path: `/home/u/Groves/rust/src`. What to put on the clipboard.
    Absolute,
    /// The home directory as `~`: `~/Groves/rust/src`. What to show.
    Tilde,
}

/// The path of a [`Location::Grove`] as a process inside that grove sees it; `None` for any other
/// location (a grove does not see them under a name this crate can state).
///
/// A grove's home is bind-mounted onto itself (`spec::container_spec`: the home is both source
/// and destination, whether the grove has its own home or shares the host's), so the path inside
/// is the path on the host: `<groves>/<name>/<path>`. Total.
#[must_use]
pub fn inside(location: &Location, roots: &Roots) -> Option<PathBuf> {
    match location {
        Location::Grove { name, path } => Some(roots.groves.join(name.as_str()).join(path)),
        Location::Home { .. }
        | Location::Device { .. }
        | Location::Network { .. }
        | Location::System => None,
    }
}

/// What a path named by a process inside `grove` is, for the host: the inverse of [`inside`].
///
/// Right only for a grove whose Projects is not shared: with Projects shared, `<groves>/<grove>/Projects`
/// is the host's `~/Projects` inside the grove and a different directory on the host. Use
/// [`crate::inside_paths::resolve_inside`], which maps from the grove's definition (#1074).
/// Total.
///
/// Only the grove's own home is known to be the same place on the host, so a path under
/// `<groves>/<grove>` is [`Location::Grove`] and every other path (the grove's own `/usr`, a
/// relative path, another grove's folder, the host's home that the grove may not share) is
/// [`Location::System`]: never a path on the host that merely looks alike (claim P3b
/// `inside_round_trips`).
#[must_use]
pub fn from_inside(grove: &GroveName, path: &Path, roots: &Roots) -> Location {
    match locate(path, roots) {
        Location::Grove { name, path } if &name == grove => Location::Grove { name, path },
        Location::Grove { .. }
        | Location::Home { .. }
        | Location::Device { .. }
        | Location::Network { .. }
        | Location::System => Location::System,
    }
}

/// The text of a location for the clipboard or the screen, as seen from `seen_from`. `None` for a
/// location that does not keep its whole path ([`Location::Device`], [`Location::Network`] and
/// [`Location::System`]): the caller holds the original path and shows that.
///
/// A grove's folder is written the same from the host and from inside that grove; from another
/// grove it is written as the host path too, which is the path to paste into the host. With
/// [`PathForm::Tilde`] a path under the home reads `~/...`. Total.
#[must_use]
pub fn path_text(
    location: &Location,
    roots: &Roots,
    _seen_from: &Place,
    form: PathForm,
) -> Option<String> {
    let full = match location {
        Location::Grove { .. } => inside(location, roots)?,
        Location::Home { path } => roots.home.join(path),
        Location::Device { .. } | Location::Network { .. } | Location::System => return None,
    };
    let text = match (form, full.strip_prefix(&roots.home)) {
        (PathForm::Tilde, Ok(rest)) if rest.as_os_str().is_empty() => "~".to_owned(),
        (PathForm::Tilde, Ok(rest)) => format!("~/{}", rest.to_string_lossy()),
        (PathForm::Absolute, _) | (PathForm::Tilde, Err(_)) => full.to_string_lossy().into_owned(),
    };
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots() -> Roots {
        Roots {
            home: "/home/u".into(),
            groves: "/home/u/Groves".into(),
        }
    }

    fn name(s: &str) -> GroveName {
        GroveName::parse(s).expect("a valid name")
    }

    #[test]
    fn a_path_in_a_grove_reads_as_the_grove_and_the_rest() {
        let l = locate(Path::new("/home/u/Groves/rust/src"), &roots());
        assert_eq!(
            l,
            Location::Grove {
                name: name("rust"),
                path: "src".into()
            }
        );
        assert_eq!(l.segments(), ["rust", "src"]);
    }

    #[test]
    fn the_realms() {
        let r = roots();
        assert_eq!(
            locate(Path::new("/home/u/Documents/a.txt"), &r).segments(),
            ["Home", "Documents", "a.txt"]
        );
        assert_eq!(locate(Path::new("/home/u"), &r).segments(), ["Home"]);
        assert_eq!(
            locate(Path::new("/run/media/u/STICK/photos"), &r).segments(),
            ["STICK", "photos"]
        );
        assert_eq!(
            locate(
                Path::new("/run/user/1000/gvfs/sftp:host=example.org/srv"),
                &r
            )
            .segments(),
            ["sftp:host=example.org", "srv"]
        );
        assert_eq!(locate(Path::new("/usr/bin"), &r), Location::System);
        assert_eq!(locate(Path::new("relative/path"), &r), Location::System);
    }

    #[test]
    fn the_groves_directory_itself_and_bad_names_are_home() {
        let r = roots();
        for p in ["/home/u/Groves", "/home/u/Groves/Not_A_Name/x"] {
            assert!(
                matches!(locate(Path::new(p), &r), Location::Home { .. }),
                "{p}"
            );
        }
    }

    #[test]
    fn dots_are_resolved_before_the_decision() {
        let r = roots();
        assert_eq!(
            locate(Path::new("/home/u/Groves/rust/../go/./x"), &r).grove(),
            Some(&name("go"))
        );
        assert_eq!(
            locate(Path::new("/home/u/Groves/rust/../../Documents"), &r),
            Location::Home {
                path: "Documents".into()
            }
        );
        assert_eq!(locate(Path::new("/../../usr"), &r), Location::System);
    }

    #[test]
    fn inside_and_back() {
        let r = roots();
        let l = locate(Path::new("/home/u/Groves/rust/src/main.rs"), &r);
        let inside_path = inside(&l, &r);
        assert_eq!(
            inside_path.as_deref(),
            Some(Path::new("/home/u/Groves/rust/src/main.rs"))
        );
        assert_eq!(
            from_inside(
                &name("rust"),
                inside_path.as_deref().unwrap_or(Path::new("")),
                &r
            ),
            l
        );
        // Not this grove's: the system realm, never a host path.
        assert_eq!(
            from_inside(&name("go"), Path::new("/home/u/Groves/rust/x"), &r),
            Location::System
        );
        assert_eq!(
            from_inside(&name("rust"), Path::new("/usr/bin"), &r),
            Location::System
        );
        assert_eq!(
            from_inside(&name("rust"), Path::new("/home/u/Documents"), &r),
            Location::System
        );
        assert_eq!(
            from_inside(&name("rust"), Path::new("rel"), &r),
            Location::System
        );
        assert_eq!(inside(&Location::System, &r), None);
    }

    #[test]
    fn path_text_for_the_clipboard_and_the_screen() {
        let r = roots();
        let host = Place::Host;
        let g = locate(Path::new("/home/u/Groves/rust/src"), &r);
        assert_eq!(
            path_text(&g, &r, &host, PathForm::Absolute).as_deref(),
            Some("/home/u/Groves/rust/src")
        );
        assert_eq!(
            path_text(&g, &r, &host, PathForm::Tilde).as_deref(),
            Some("~/Groves/rust/src")
        );
        let h = locate(Path::new("/home/u"), &r);
        assert_eq!(
            path_text(&h, &r, &Place::Grove(name("rust")), PathForm::Tilde).as_deref(),
            Some("~")
        );
        let d = locate(Path::new("/home/u/Documents/a b.txt"), &r);
        assert_eq!(
            path_text(&d, &r, &host, PathForm::Tilde).as_deref(),
            Some("~/Documents/a b.txt")
        );
        assert_eq!(
            path_text(&Location::System, &r, &host, PathForm::Absolute),
            None
        );
    }
}
