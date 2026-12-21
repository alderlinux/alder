//! Drives and discs (#790): the Devices rows and their states, what a click does in each, and what
//! the window does when a drive goes away. Phones and cameras have an issue of their own.
use std::collections::BTreeMap;

use alder_fileops::{
    Device, DeviceAccess, DeviceEvent, DeviceId, DeviceKind, DeviceState, FsError, Name, Path,
};
use alder_view::{
    Action, ActionId, IconName, Label, Lead, Row, RowId, Text, Tone, Trailing, ViewError,
};

use crate::messages::bytes;
use crate::{Command, State};

/// The prefix of a device's row id; its eject command is `eject-device-<n>`.
pub(crate) const ROW: &str = "device-";
/// The prefix of a device's eject command.
pub(crate) const EJECT: &str = "eject-device-";

/// Something to say once, which no earlier event of this window has said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub tone: Tone,
}

/// What a click on a device's row does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Click {
    Mount(DeviceId),
    Open(Path),
    /// Busy, or waiting to be pulled out.
    Nothing,
}

/// The click for a device in its present state.
#[must_use]
pub fn click(device: &Device) -> Click {
    match &device.state {
        DeviceState::NotMounted | DeviceState::Locked => Click::Mount(device.id),
        DeviceState::Mounted { mount, .. } => Click::Open(mount.clone()),
        DeviceState::Mounting | DeviceState::Unmounting | DeviceState::SafeToRemove => {
            Click::Nothing
        }
    }
}

/// Whether the sidebar lists this device here.
pub(crate) fn listed(device: &Device) -> bool {
    matches!(device.kind, DeviceKind::Drive | DeviceKind::Disc)
}

/// Applies one event of the port to a list kept in the port's order (by id).
pub fn apply(devices: &mut Vec<Device>, event: DeviceEvent) {
    match event {
        DeviceEvent::Added(device) | DeviceEvent::Changed(device) => {
            match devices.binary_search_by_key(&device.id, |d| d.id) {
                Ok(at) => {
                    if let Some(slot) = devices.get_mut(at) {
                        *slot = device;
                    }
                }
                Err(at) => devices.insert(at, device),
            }
        }
        DeviceEvent::Removed { id, .. } => devices.retain(|d| d.id != id),
    }
}

fn holding<'a>(devices: &'a [Device], path: &Path) -> Option<&'a Device> {
    devices
        .iter()
        .find(|d| matches!(&d.state, DeviceState::Mounted { mount, .. } if path.starts_with(mount)))
}

/// Whether `path` is on a drive or disc nothing can be written to.
#[must_use]
pub fn read_only(devices: &[Device], path: &Path) -> bool {
    holding(devices, path).is_some_and(|d| d.access == DeviceAccess::ReadOnly)
}

/// Why nothing may be copied or moved into `destination`, in a sentence.
#[must_use]
pub fn refusal(devices: &[Device], destination: &Path) -> Option<String> {
    let device = holding(devices, destination)?;
    (device.access == DeviceAccess::ReadOnly).then(|| {
        format!(
            "{} is read only, so nothing can be added to it.",
            device.label
        )
    })
}

/// Why a mount failed, in words.
#[must_use]
pub fn mount_failure(label: &str, error: &FsError) -> String {
    if matches!(
        error,
        FsError::NeedsPassword(_) | FsError::WrongPassword(_) | FsError::NotSupportedHere(_)
    ) {
        format!("{label} is encrypted, which Files cannot open yet.")
    } else {
        format!("Cannot open {label}: {error}.")
    }
}

/// The sidebar row of one device.
pub(crate) fn row(device: &Device) -> Result<Row, ViewError> {
    let id = device.id.get();
    let name = device.label.as_str();
    let title = if name.trim().is_empty() {
        "Drive"
    } else {
        name
    };
    let icon = if device.access == DeviceAccess::ReadOnly {
        // Not in the kit's set; the icon theme's own lock.
        "changes-prevent"
    } else if device.kind == DeviceKind::Disc {
        "media-optical"
    } else {
        "usb"
    };
    let mut said = title.to_owned();
    if device.access == DeviceAccess::ReadOnly {
        said.push_str(", read only");
    }
    let mut enabled = true;
    let trailing = match &device.state {
        DeviceState::NotMounted | DeviceState::Locked => {
            said.push_str(", not mounted");
            Trailing::None
        }
        DeviceState::Mounting => {
            said.push_str(", opening");
            Trailing::Busy
        }
        DeviceState::Mounted { free, .. } => {
            if device.ejectable {
                Trailing::Action(
                    Action::new(
                        ActionId::new(format!("{EJECT}{id}"))?,
                        Text::new("Eject"),
                        Label::new(format!("Eject {title}"))?,
                    )
                    .with_icon(IconName::new("eject")?),
                )
            } else {
                Trailing::Text(Text::new(format!("{} free", bytes(*free))))
            }
        }
        DeviceState::Unmounting => {
            said.push_str(", ejecting");
            Trailing::Text(Text::new("Ejecting…"))
        }
        DeviceState::SafeToRemove => {
            said.push_str(", can be removed");
            enabled = false;
            Trailing::None
        }
    };
    Ok(Row {
        id: RowId::new(format!("{ROW}{id}"))?,
        lead: Lead::Icon(IconName::new(icon)?),
        title: Text::new(title),
        subtitle: None,
        trailing,
        label: Label::new(said)?,
        enabled,
    })
}

/// Where each mounted device is.
pub(crate) fn mounts(devices: &[Device]) -> BTreeMap<DeviceId, Path> {
    devices
        .iter()
        .filter_map(|d| match &d.state {
            DeviceState::Mounted { mount, .. } => Some((d.id, mount.clone())),
            DeviceState::NotMounted
            | DeviceState::Mounting
            | DeviceState::Locked
            | DeviceState::Unmounting
            | DeviceState::SafeToRemove => None,
        })
        .collect()
}

impl State {
    /// What to say once about the latest event, if anything.
    pub fn take_notice(&mut self) -> Option<Notice> {
        self.notice.take()
    }

    pub(crate) fn device_clicked(&mut self, id: DeviceId) -> Command {
        match self.places.devices.iter().find(|d| d.id == id).map(click) {
            Some(Click::Mount(id)) => {
                self.opening = Some(id);
                Command::Mount(id)
            }
            Some(Click::Open(mount)) => self.go_to(mount),
            Some(Click::Nothing) | None => Command::None,
        }
    }

    pub(crate) fn mount_failed(&mut self, id: DeviceId, error: &FsError) -> Command {
        if self.opening == Some(id) {
            self.opening = None;
        }
        let label = self
            .places
            .devices
            .iter()
            .find(|d| d.id == id)
            .map_or_else(|| "the drive".to_owned(), |d| d.label.to_string());
        self.notice = Some(Notice {
            text: mount_failure(&label, error),
            tone: Tone::Danger,
        });
        Command::Redraw
    }

    /// The eject succeeded: the only time Files says a drive can be removed.
    pub(crate) fn ejected(&mut self, label: &Name) -> Command {
        self.notice = Some(Notice {
            text: format!("{label} can be removed"),
            tone: Tone::Ok,
        });
        Command::Redraw
    }

    /// Takes the new list of devices and leaves whatever is no longer mounted.
    pub(crate) fn devices_changed(&mut self, devices: Vec<Device>) -> Command {
        let before = std::mem::replace(&mut self.places.devices, devices);
        let now = mounts(&self.places.devices);
        let mut command = Command::Redraw;
        for (id, mount) in std::mem::take(&mut self.mounts) {
            let old = before.iter().find(|d| d.id == id);
            let new = self.places.devices.iter().find(|d| d.id == id);
            // Still being mounted or ejected: it has not gone yet.
            if new
                .is_some_and(|d| matches!(d.state, DeviceState::Mounting | DeviceState::Unmounting))
            {
                self.mounts.insert(id, mount);
                continue;
            }
            if now.get(&id) == Some(&mount) {
                continue;
            }
            // Ejected here: "can be removed" has been said, or is about to be.
            let ejected = old
                .into_iter()
                .chain(new)
                .any(|d| matches!(d.state, DeviceState::Unmounting | DeviceState::SafeToRemove));
            let label = old
                .or(new)
                .map_or_else(|| "The drive".to_owned(), |d| d.label.to_string());
            if let Some(next) = self.leave(&mount, &label, ejected) {
                command = next;
            }
        }
        self.mounts.extend(now);
        if let Some(id) = self.opening {
            match self.places.devices.iter().find(|d| d.id == id) {
                Some(Device {
                    state: DeviceState::Mounted { mount, .. },
                    ..
                }) => {
                    let mount = mount.clone();
                    self.opening = None;
                    command = self.go_to(mount);
                }
                Some(_) => {}
                None => self.opening = None,
            }
        }
        command
    }

    /// Closes the tabs on `mount`, forgets it in every history, and moves the window Home if it
    /// is showing it. Returns the listing to read in that case.
    fn leave(&mut self, mount: &Path, label: &str, quiet: bool) -> Option<Command> {
        self.places.volumes.retain(|v| &v.mount != mount);
        let on = |p: &Path| p.starts_with(mount);
        let tabs = self.parked.len();
        self.parked
            .retain(|_, tab| !tab.current.as_ref().is_some_and(&on));
        let closed = self.parked.len() != tabs;
        for tab in self
            .parked
            .values_mut()
            .chain(std::iter::once(&mut self.tab))
        {
            tab.back.retain(|p| !on(p));
            tab.forward.retain(|p| !on(p));
        }
        let showing = self.current().is_some_and(on);
        if !quiet && (showing || closed) {
            self.notice = Some(Notice {
                text: if showing {
                    format!("{label} was removed. Showing Home.")
                } else {
                    format!("{label} was removed, so its tabs were closed.")
                },
                tone: Tone::Warn,
            });
        }
        showing.then(|| {
            let home = self.places.home.clone().unwrap_or_else(Path::root);
            self.visit(home)
        })
    }
}
