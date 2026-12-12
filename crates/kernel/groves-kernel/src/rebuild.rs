//! Rebuilding a grove from a record (#570), for a restore from a Home backup.
//!
//! A record says what grove there was: a name, an image and a settings version. The plan says
//! what to create: a fresh identity, the record's name and image. The plan ends in the existing
//! Create, which keeps a home that is already there and makes one that is not; there is no new
//! lifecycle state, and the plan holds no removal and no write into a home (claim GB1).

use crate::ids::{GroveId, GroveName, IdError, ImageRef};

/// The version of the settings record this Groves reads and writes.
pub const SETTINGS_VERSION: u32 = 1;

/// What a record asks for, as plain text and a version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted<'a> {
    /// The grove's name.
    pub name: &'a str,
    /// The image it is created from.
    pub image: &'a str,
    /// The version of the record's settings.
    pub version: u32,
}

/// A grove that already exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken<'a> {
    /// Its identity.
    pub id: &'a GroveId,
    /// Its name.
    pub name: &'a GroveName,
}

/// What to create. The home is `~/Groves/<name>`; the grove is not the default for new tabs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// A fresh identity.
    pub id: GroveId,
    /// The record's name.
    pub name: GroveName,
    /// The record's image.
    pub image: ImageRef,
}

/// Why a record is not rebuilt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The name is not a grove name (so not a single path component either).
    BadName(IdError),
    /// The image is not an image reference.
    BadImage(IdError),
    /// A grove of that name exists; it is never replaced.
    NameTaken,
    /// The fresh identity is one an existing grove has; ask again with another.
    IdInUse,
    /// The record is newer than this Groves reads.
    TooNew {
        /// The record's version.
        version: u32,
    },
}

/// The plan for a record, or why there is none. `fresh` is the identity the new grove would get.
///
/// # Errors
///
/// [`Refusal`] names the rule the record broke.
pub fn plan(wanted: &Wanted<'_>, existing: &[Taken<'_>], fresh: GroveId) -> Result<Plan, Refusal> {
    if wanted.version > SETTINGS_VERSION {
        return Err(Refusal::TooNew {
            version: wanted.version,
        });
    }
    let name = GroveName::parse(wanted.name).map_err(Refusal::BadName)?;
    let image = ImageRef::parse(wanted.image).map_err(Refusal::BadImage)?;
    if existing.iter().any(|t| *t.name == name) {
        return Err(Refusal::NameTaken);
    }
    if existing.iter().any(|t| *t.id == fresh) {
        return Err(Refusal::IdInUse);
    }
    Ok(Plan {
        id: fresh,
        name,
        image,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> GroveId {
        GroveId::parse(&alloc::format!("{n:02x}").repeat(16)).unwrap()
    }

    #[test]
    fn a_free_name_is_planned() {
        let w = Wanted {
            name: "work",
            image: "docker.io/library/alpine:3.21",
            version: 1,
        };
        let p = plan(&w, &[], id(1)).unwrap();
        assert_eq!((p.name.as_str(), p.id), ("work", id(1)));
    }

    #[test]
    fn a_taken_name_a_newer_record_and_a_bad_name_are_refused() {
        let name = GroveName::parse("work").unwrap();
        let other = id(9);
        let taken = [Taken {
            id: &other,
            name: &name,
        }];
        let mut w = Wanted {
            name: "work",
            image: "docker.io/library/alpine:3.21",
            version: 1,
        };
        assert_eq!(plan(&w, &taken, id(1)), Err(Refusal::NameTaken));
        w.version = 2;
        assert_eq!(plan(&w, &[], id(1)), Err(Refusal::TooNew { version: 2 }));
        w.version = 1;
        w.name = "../etc";
        assert!(matches!(plan(&w, &[], id(1)), Err(Refusal::BadName(_))));
        w.name = "ok";
        w.image = "";
        assert!(matches!(plan(&w, &[], id(1)), Err(Refusal::BadImage(_))));
        w.image = "docker.io/library/alpine:3.21";
        w.name = "fresh";
        assert_eq!(plan(&w, &taken, id(9)), Err(Refusal::IdInUse));
    }
}
