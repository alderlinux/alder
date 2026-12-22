use std::collections::BTreeMap;

use alder_fileops::{Device, DeviceId, DeviceState, GroveName, Name, Path, Volume};
use alder_view::{
    Action, ActionId, AppIconName, Brand, Chip, Dye, IconName, Label, Lead, Monogram, Row, RowId,
    Section, Sidebar, Text, Tone, Trailing, ViewError,
};

use crate::bookmarks::Bookmark;
use crate::messages::bytes;

/// The caller supplies the order, identity, location and appearance of groves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grove {
    /// Original port row, also used by shared handoff planning.
    pub info: groves_core::port::GroveInfo,
    /// The folder represented by this row.
    pub home: Path,
    /// Monogram supplied by the port.
    pub monogram: Monogram,
    /// Token role for the monogram.
    pub dye: Dye,
}

impl Grove {
    fn running(&self) -> bool {
        use groves_core::port::GroveState;
        matches!(self.info.state, GroveState::Running | GroveState::Updating)
    }

    pub(crate) fn chip(&self) -> Chip {
        Chip::Grove {
            monogram: self.monogram,
            dye: self.dye,
            name: Text::new(self.info.name.as_str()),
        }
    }
}

/// Sidebar data from the caller; never inferred from the process environment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    /// The user’s home path when known.
    pub home: Option<Path>,
    /// Port order, or None when unavailable. An empty list also omits the section.
    pub groves: Option<Vec<Grove>>,
    /// Mounted volumes from the Volumes port.
    pub volumes: Vec<Volume>,
    /// Drives, discs, phones and cameras from the Devices port, mounted or not (#790). A volume
    /// that is one of these is drawn as the device.
    pub devices: Vec<Device>,
    /// Show the eject affordance on removable devices instead of available space.
    pub show_eject: bool,
    /// Named network places before Connect to server.
    pub network: Vec<(RowId, Text)>,
    /// GTK's bookmarks to local folders, in file order, each with whether it is still there.
    pub bookmarks: Vec<Bookmark>,
    /// Number of items in the Trash, only when known.
    pub trash_count: Option<u32>,
}

fn row(id: RowId, lead: Lead, title: &str, trailing: Trailing) -> Result<Row, ViewError> {
    Ok(Row {
        id,
        lead,
        title: Text::new(title),
        label: Label::new(title)?,
        subtitle: None,
        trailing,
        enabled: true,
    })
}

fn place(id: &str, icon: &str, title: &str, trailing: Trailing) -> Result<Row, ViewError> {
    row(
        RowId::new(id)?,
        Lead::Icon(IconName::new(icon)?),
        title,
        trailing,
    )
}

/// The volumes a person would call drives. On an ostree or bootc system the read-only root, the
/// deployment mounts (`/sysroot`, `/etc`, `/var`, `/boot`, the ESP) are plumbing, and so is
/// every mount below them but the user's own places. The Devices list shows the rest.
fn listed(volumes: &[Volume]) -> impl Iterator<Item = &Volume> {
    let ostree = volumes.iter().any(|v| mount_is(v, &["sysroot"]));
    volumes.iter().filter(move |v| !plumbing(&v.mount, ostree))
}

/// Whether a volume is part of this computer's own disk as the person meets it: it holds their
/// home (`/`, `/var`, `/home` or `/var/home`, whichever are mounted). `/home` is a link to
/// `/var/home` on an ostree system, so the home is resolved before it is compared. A drive the
/// person mounts is never above their home, and a removable one stays a drive even when it is.
fn holds_home(volume: &Volume, home: &Path, ostree: bool) -> bool {
    let mut names = home.names().iter().map(Name::as_str).collect::<Vec<_>>();
    if ostree && names.first() == Some(&"home") {
        names.insert(0, "var");
    }
    let mount = volume.mount.names();
    !volume.ejectable
        && mount.len() <= names.len()
        && mount.iter().zip(names).all(|(a, b)| a.as_str() == b)
}

fn mount_is(volume: &Volume, names: &[&str]) -> bool {
    let have = volume.mount.names();
    have.len() == names.len() && have.iter().zip(names).all(|(a, b)| a.as_str() == *b)
}

fn plumbing(mount: &Path, ostree: bool) -> bool {
    let names = mount.names();
    let Some(first) = names.first().map(Name::as_str) else {
        // The root: a drive on an ordinary system, plumbing on an ostree one.
        return ostree;
    };
    let second = names.get(1).map(Name::as_str);
    match first {
        "sysroot" | "etc" | "boot" | "efi" | "usr" | "ostree" | "sbin" | "bin" | "lib"
        | "lib64" => {
            // `/boot/efi` and the like are on a plain system too, but never a place to browse.
            true
        }
        "var" => !matches!(second, Some("home" | "mnt" | "media")),
        _ => false,
    }
}

/// The one row for this computer: the deepest volume holding the home gives the free space.
fn computer_row(volume: &Volume) -> Result<Row, ViewError> {
    place(
        &format!("volume-{}", volume.id.get()),
        "laptop",
        "This computer",
        Trailing::Text(Text::new(format!("{} free", bytes(volume.free)))),
    )
}

fn device(volume: &Volume, show_eject: bool) -> Result<Row, ViewError> {
    let id = volume.id.get();
    let icon = if volume.ejectable { "usb" } else { "laptop" };
    let trailing = if volume.ejectable && show_eject {
        let action = Action::new(
            ActionId::new(format!("eject-{id}"))?,
            Text::new("Eject"),
            Label::new(format!("Eject {}", volume.label))?,
        )
        .with_icon(IconName::new("eject")?);
        Trailing::Action(action)
    } else {
        Trailing::Text(Text::new(format!("{} free", bytes(volume.free))))
    };
    // A valid mount name can be all whitespace; the kit and command table
    // require a nonblank accessible name. Keep the mount and row id intact.
    let label = volume.label.as_str();
    let title = if label.trim().is_empty() {
        "Volume"
    } else {
        label
    };
    place(&format!("volume-{id}"), icon, title, trailing)
}

impl Places {
    fn ostree(&self) -> bool {
        self.volumes.iter().any(|v| mount_is(v, &["sysroot"]))
    }

    /// This computer's volume and where its row leads: the root on an ordinary system, the home
    /// on an ostree one, whose root is not the person's to browse.
    pub(crate) fn computer(&self) -> Option<(&Volume, Path)> {
        let home = self.home.as_ref()?;
        let ostree = self.ostree();
        let volume = self
            .volumes
            .iter()
            .filter(|v| holds_home(v, home, ostree))
            .max_by_key(|v| v.mount.names().len())?;
        let target = if ostree {
            home.clone()
        } else {
            std::iter::successors(Some(home.clone()), Path::parent).last()?
        };
        Some((volume, target))
    }

    pub(crate) fn sidebar(
        &self,
        current: &Path,
        active: Option<&GroveName>,
        mounts: &BTreeMap<DeviceId, Path>,
    ) -> Result<Sidebar, ViewError> {
        let mut selected = None;
        if let Some(home) = &self.home {
            if current == home {
                selected = Some(RowId::new("home")?);
            } else if current.is_below(home)
                && let Some(name) = current.names().get(home.names().len())
                && matches!(name.as_str(), "Projects" | "Downloads" | "Pictures")
            {
                selected = Some(RowId::new(name.as_str().to_ascii_lowercase())?);
            }
        }
        let mut sections = vec![Section {
            heading: None,
            rows: vec![
                place("home", "house", "Home", Trailing::None)?,
                place("recent", "clock", "Recents", Trailing::None)?,
                place("starred", "star", "Starred", Trailing::None)?,
                place("projects", "folder-git-2", "Projects", Trailing::None)?,
                place("downloads", "download", "Downloads", Trailing::None)?,
                place("pictures", "image", "Pictures", Trailing::None)?,
            ],
        }];
        if let Some(groves) = &self.groves
            && !groves.is_empty()
        {
            let mut rows = Vec::new();
            for grove in groves {
                let id = RowId::new(format!("g-{}", grove.info.name))?;
                if active == Some(&grove.info.name) {
                    selected = Some(id.clone());
                }
                rows.push(row(
                    id,
                    Lead::Grove(grove.monogram, grove.dye),
                    grove.info.name.as_str(),
                    Trailing::Dot(if grove.running() {
                        Tone::Ok
                    } else {
                        Tone::Neutral
                    }),
                )?);
            }
            sections.push(Section {
                heading: Some(Text::new("Groves")),
                rows,
            });
        }
        let mut marks = Vec::new();
        for (index, mark) in self.bookmarks.iter().enumerate() {
            let id = RowId::new(format!("bm-{index}"))?;
            if current == &mark.path && selected.is_none() && !mark.missing {
                selected = Some(id.clone());
            }
            let mut line = row(
                id,
                Lead::Icon(IconName::new("folder")?),
                &mark.title,
                if mark.missing {
                    Trailing::Text(Text::new("Not found"))
                } else {
                    Trailing::None
                },
            )?;
            line.label = Label::new(if mark.missing {
                format!("{}, folder not found", mark.title)
            } else {
                mark.title.clone()
            })?;
            marks.push(line);
        }
        if !marks.is_empty() {
            sections.push(Section {
                heading: Some(Text::new("Bookmarks")),
                rows: marks,
            });
        }
        let mut devices = Vec::new();
        let ostree = self.ostree();
        if let Some((volume, target)) = self.computer() {
            let row = computer_row(volume)?;
            if current == &target && selected.is_none() {
                selected = Some(row.id.clone());
            }
            devices.push(row);
        }
        for volume in listed(&self.volumes) {
            if self
                .home
                .as_ref()
                .is_some_and(|home| holds_home(volume, home, ostree))
            {
                continue;
            }
            if mounts.values().any(|mount| mount == &volume.mount) {
                continue;
            }
            let row = device(volume, self.show_eject)?;
            if current == &volume.mount && selected.is_none() {
                selected = Some(row.id.clone());
            }
            devices.push(row);
        }
        for drive in self.devices.iter().filter(|d| crate::devices::listed(d)) {
            if let DeviceState::Mounted { mount, .. } = &drive.state {
                if plumbing(mount, ostree) {
                    continue;
                }
                if current == mount && selected.is_none() {
                    selected = Some(crate::devices::row(drive)?.id);
                }
            }
            devices.push(crate::devices::row(drive)?);
        }
        sections.push(Section {
            heading: Some(Text::new("Devices")),
            rows: devices,
        });
        let mut network = Vec::new();
        for (id, title) in &self.network {
            network.push(row(
                id.clone(),
                Lead::Icon(IconName::new("server")?),
                title.as_str(),
                Trailing::None,
            )?);
        }
        network.push(place(
            "connect",
            "plus",
            "Connect to server…",
            Trailing::None,
        )?);
        sections.push(Section {
            heading: Some(Text::new("Network")),
            rows: network,
        });
        sections.push(Section {
            heading: None,
            rows: vec![place(
                "trash",
                "trash-2",
                "Trash",
                self.trash_count.map_or(Trailing::None, Trailing::Count),
            )?],
        });
        Sidebar::new(
            Label::new("Places")?,
            Some(Brand {
                app: AppIconName::new("dev.alderlinux.Files")?,
                title: Text::new("Files"),
            }),
            sections,
            selected,
        )
    }
}
