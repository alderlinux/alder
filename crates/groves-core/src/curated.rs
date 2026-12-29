//! The curated list of distributions, and how an image is named on a card.
//!
//! The list is a proposal pending the owner's decision (backlog #9): the
//! image names are the Toolbx project's and are not yet pulled in CI.

use groves_kernel::{GroveName, ImageRef};

/// One of the six colours of the monogram tiles. Never the accent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    /// `#B98728`.
    Ochre,
    /// `#4A7DA0`.
    Fen,
    /// `#5F6D78`.
    Slate,
    /// `#B4534A`.
    Clay,
    /// `#4E8A6A`.
    Moss,
    /// `#6A569C`.
    Heather,
}

impl Tile {
    /// The token name in `tokens.json` (`color.grove.*`).
    #[must_use]
    pub fn token(self) -> &'static str {
        match self {
            Self::Ochre => "ochre",
            Self::Fen => "fen",
            Self::Slate => "slate",
            Self::Clay => "clay",
            Self::Moss => "moss",
            Self::Heather => "heather",
        }
    }
}

/// A distribution offered in the create dialog.
#[derive(Clone, Copy, Debug)]
pub struct Distro {
    /// Words on the card, e.g. `Ubuntu 26.04 LTS`.
    pub title: &'static str,
    /// The image to pull.
    pub image: &'static str,
    /// Tile colour.
    pub tile: Tile,
    /// The name suggested for a first grove.
    pub suggested: &'static str,
    /// Whether this pre-baked image runs with `groves-init` (rather than the `distrobox-init`
    /// package-bootstrapping fallback).
    pub groves_init: bool,
}

/// Six distributions, in the order of the dialog.
pub const CURATED: [Distro; 6] = [
    Distro {
        title: "Ubuntu 26.04 LTS",
        image: "quay.io/toolbx/ubuntu-toolbox:26.04",
        tile: Tile::Ochre,
        suggested: "work",
        groves_init: true,
    },
    Distro {
        title: "Fedora 45",
        image: "registry.fedoraproject.org/fedora-toolbox:45",
        tile: Tile::Fen,
        suggested: "rust",
        groves_init: true,
    },
    Distro {
        title: "Arch Linux",
        image: "quay.io/toolbx/arch-toolbox:latest",
        tile: Tile::Slate,
        suggested: "sandbox",
        groves_init: true,
    },
    Distro {
        title: "Debian 13",
        image: "quay.io/toolbx-images/debian-toolbox:13",
        tile: Tile::Clay,
        suggested: "data",
        groves_init: true,
    },
    Distro {
        title: "openSUSE Tumbleweed",
        image: "registry.opensuse.org/opensuse/distrobox:latest",
        tile: Tile::Moss,
        suggested: "suse",
        groves_init: true,
    },
    Distro {
        title: "Alpine 3.21",
        image: "docker.io/library/alpine:3.21",
        tile: Tile::Heather,
        suggested: "alpine",
        groves_init: false,
    },
];

/// Whether `image` is a pre-baked curated image eligible for `groves-init`.
///
/// Bare base images (including Alpine 3.21) and arbitrary user images return
/// `false` so they continue using the `distrobox-init` fallback.
#[must_use]
pub fn supports_groves_init(image: &ImageRef) -> bool {
    CURATED
        .iter()
        .any(|d| d.groves_init && d.image == image.as_str())
}

/// The catalogue keys, in [`CURATED`]'s order: what `CreateCurated` and the command line name a
/// distribution by, never an image reference.
pub const KEYS: [&str; 6] = ["ubuntu", "fedora", "arch", "debian", "opensuse", "alpine"];

/// The distribution a catalogue key names.
#[must_use]
pub fn by_key(key: &str) -> Option<&'static Distro> {
    KEYS.iter()
        .position(|k| *k == key)
        .and_then(|i| CURATED.get(i))
}

/// A validated first-run distribution choice carried to Groves' New grove sheet (#1085, 16g).
///
/// Closed to the three first-run starting points (Fedora, Ubuntu, Arch); never a command, path,
/// or arbitrary container image reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StarterDistro {
    /// Fedora (`"fedora"`).
    Fedora,
    /// Ubuntu (`"ubuntu"`).
    Ubuntu,
    /// Arch Linux (`"arch"`).
    Arch,
}

impl StarterDistro {
    /// Every starting-point choice, in the order of Terminal's first-run sheet (16g).
    pub const ALL: [Self; 3] = [Self::Fedora, Self::Ubuntu, Self::Arch];

    /// The catalogue key of this choice.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Fedora => "fedora",
            Self::Ubuntu => "ubuntu",
            Self::Arch => "arch",
        }
    }

    /// Parse a starter distribution key. Rejects anything outside `fedora`, `ubuntu`, `arch`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "fedora" => Some(Self::Fedora),
            "ubuntu" => Some(Self::Ubuntu),
            "arch" => Some(Self::Arch),
            _ => None,
        }
    }

    /// Index of this distribution in [`CURATED`].
    #[must_use]
    pub fn curated_index(self) -> usize {
        KEYS.iter().position(|k| *k == self.key()).unwrap_or(0)
    }

    /// The curated catalogue entry for this choice.
    #[must_use]
    pub fn distro(self) -> &'static Distro {
        &CURATED[self.curated_index()]
    }
}

#[cfg(test)]
mod starter_tests {
    use super::*;

    #[test]
    fn starter_distro_maps_to_curated_catalogue_and_rejects_arbitrary_values() {
        for choice in StarterDistro::ALL {
            assert_eq!(StarterDistro::parse(choice.key()), Some(choice));
            assert_eq!(KEYS[choice.curated_index()], choice.key());
            assert_eq!(
                choice.distro().image,
                by_key(choice.key()).expect("in catalogue").image
            );
        }
        for rejected in [
            "",
            "Fedora",
            "UBUNTU",
            "debian",
            "alpine",
            "opensuse",
            "fedora ",
            "quay.io/toolbx/ubuntu-toolbox:26.04",
            "/bin/sh",
            "fedora;rm -rf /",
            "../fedora",
        ] {
            assert_eq!(StarterDistro::parse(rejected), None, "{rejected:?}");
        }
    }
}

/// What a card says about an image: the release in words and the tile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    /// `Fedora 45`, or the image's own name when it is not recognised.
    pub title: String,
    /// The tile colour.
    pub tile: Tile,
}

/// Name an image for a card. Curated images use their title; known families
/// are named from the tag; anything else uses its short name and a colour
/// taken from the grove's name, so it stays the same.
#[must_use]
pub fn identify(image: &ImageRef, name: &GroveName) -> Identity {
    if let Some(d) = CURATED.iter().find(|d| d.image == image.as_str()) {
        return Identity {
            title: d.title.to_owned(),
            tile: d.tile,
        };
    }
    let short = image.short();
    let (repo, tag) = short.split_once(':').unwrap_or((short, "latest"));
    let families: [(&str, &str, Tile); 8] = [
        ("ubuntu", "Ubuntu", Tile::Ochre),
        ("fedora", "Fedora", Tile::Fen),
        ("arch", "Arch Linux", Tile::Slate),
        ("debian", "Debian", Tile::Clay),
        ("opensuse", "openSUSE", Tile::Moss),
        ("alpine", "Alpine", Tile::Heather),
        ("rocky", "Rocky Linux", Tile::Moss),
        ("alma", "AlmaLinux", Tile::Fen),
    ];
    for (key, title, tile) in families {
        if repo.starts_with(key) {
            let words = if tag == "latest" || tag == "rolling" {
                title.to_owned()
            } else {
                format!("{title} {tag}")
            };
            return Identity { title: words, tile };
        }
    }
    let palette = [
        Tile::Ochre,
        Tile::Fen,
        Tile::Slate,
        Tile::Clay,
        Tile::Moss,
        Tile::Heather,
    ];
    let sum = name
        .as_str()
        .bytes()
        .fold(0usize, |a, b| a.wrapping_add(usize::from(b)));
    let tile = palette
        .get(sum.checked_rem(palette.len()).unwrap_or(0))
        .copied()
        .unwrap_or(Tile::Slate);
    Identity {
        title: short.to_owned(),
        tile,
    }
}
