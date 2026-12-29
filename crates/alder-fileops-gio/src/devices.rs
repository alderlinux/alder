//! [`Devices`] over GIO's volume monitor (#782, #784): what is plugged in, mounted or not, phones
//! and cameras through gvfs, mount, eject and the events.
//!
//! # What is real and what is assumed
//!
//! - The list is built from `GVolumeMonitor`: one [`Device`] per volume, a mounted one from its
//!   mount. A phone or camera is a volume whose activation root is `mtp://` or `gphoto2://`; it
//!   is [`DeviceState::Locked`] while gvfs has not mounted it, and `Mounted` when gvfs does, which
//!   it does by itself once the phone allows transfer. **That a locked phone shows as an unmounted
//!   volume is gvfs' documented behaviour and was not run against a phone.**
//! - [`DeviceState::SafeToRemove`] is set only after the unmount or eject future has resolved
//!   without error ([`GioDevices::eject`]), never before.
//! - Events come from the monitor's signals, which GIO delivers on the **default main context of
//!   the thread that created the monitor**: the app's main loop (a GTK application has one). The
//!   caller of [`subscribe`](Devices::subscribe) must be that thread. The signals only trigger a
//!   fresh snapshot, which [`diff`] compares with the last one, so a lost or doubled signal never
//!   makes an event wrong, only late.
//! - [`mount`](Devices::mount), [`mount_with`](Devices::mount_with) and
//!   [`eject`](Devices::eject) block on the default context like [`crate::GioFs`]' `Volumes::eject`.
//! - Encrypted drives are not supported here: a mount that asks for a password for a drive (not a
//!   server) is [`FsError::NotSupportedHere`] unless the caller gave one with `mount_with`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use alder_fileops::{
    Device, DeviceAccess, DeviceEvent, DeviceId, DeviceKind, DeviceState, Devices, Feed, FsError,
    Name, Secret, Size,
};
use gio::prelude::*;

use crate::convert;
use crate::system::Protected;

fn fnv(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// What the monitor says about one volume, as plain data: the input of [`device_of`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    /// A stable key: the volume's uuid, or its device node, or its name.
    pub key: String,
    pub label: String,
    /// The scheme of the volume's activation root (`mtp`, `gphoto2`, `file`...), if any.
    pub scheme: Option<String>,
    pub optical: bool,
    /// Where the volume is mounted, if it is, with its size and free space.
    pub mounted: Option<(std::path::PathBuf, u64, u64)>,
    pub read_only: bool,
    pub ejectable: bool,
}

/// The device for a volume's facts; `None` for one that has no usable name.
pub fn device_of(facts: &Facts) -> Option<Device> {
    let kind = match facts.scheme.as_deref() {
        Some("mtp") => DeviceKind::Phone,
        Some("gphoto2") => DeviceKind::Camera,
        Some(_) | None if facts.optical => DeviceKind::Disc,
        Some(_) | None => DeviceKind::Drive,
    };
    let mount = facts.mounted.as_ref().and_then(|(path, total, free)| {
        Some((convert::path_of(path)?, *total, (*free).min(*total)))
    });
    let state = match mount {
        Some((mount, total, free)) => DeviceState::Mounted {
            mount,
            total: Size::new(total),
            free: Size::new(free),
        },
        None if matches!(kind, DeviceKind::Phone | DeviceKind::Camera) => DeviceState::Locked,
        None => DeviceState::NotMounted,
    };
    let access = match kind {
        DeviceKind::Phone | DeviceKind::Camera => DeviceAccess::CopyOnly,
        DeviceKind::Disc => DeviceAccess::ReadOnly,
        DeviceKind::Drive if facts.read_only => DeviceAccess::ReadOnly,
        DeviceKind::Drive => DeviceAccess::ReadWrite,
    };
    let label = Name::new(&facts.label)
        .or_else(|_unnamed| Name::new("Drive"))
        .ok()?;
    Some(Device {
        id: DeviceId::new(fnv(&facts.key)),
        label,
        kind,
        state,
        ejectable: facts.ejectable,
        access,
    })
}

/// The events that take `old` to `new`: what was added, what changed, what was pulled out (with
/// whether it was mounted). Pure, so a recorded sequence of snapshots tests it.
pub fn diff(old: &[Device], new: &[Device]) -> Vec<DeviceEvent> {
    let mut events = Vec::new();
    for device in new {
        match old.iter().find(|o| o.id == device.id) {
            None => events.push(DeviceEvent::Added(device.clone())),
            Some(before) if before != device => events.push(DeviceEvent::Changed(device.clone())),
            Some(_) => {}
        }
    }
    for gone in old {
        if !new.iter().any(|n| n.id == gone.id) {
            events.push(DeviceEvent::Removed {
                id: gone.id,
                was_mounted: matches!(gone.state, DeviceState::Mounted { .. }),
            });
        }
    }
    events
}

/// What is true of a device because of what this adapter did to it, not what the monitor says.
#[derive(Default)]
struct Overlay {
    /// Ejected by us and still listed: `SafeToRemove`.
    ejected: BTreeSet<DeviceId>,
    /// In the middle of a mount or an eject.
    transient: BTreeMap<DeviceId, DeviceState>,
}

fn overlay(devices: Vec<Device>, over: &mut Overlay) -> Vec<Device> {
    let listed: BTreeSet<DeviceId> = devices.iter().map(|d| d.id).collect();
    over.ejected.retain(|id| listed.contains(id));
    devices
        .into_iter()
        .map(|mut d| {
            if let Some(state) = over.transient.get(&d.id) {
                d.state = state.clone();
            } else if over.ejected.contains(&d.id)
                && !matches!(d.state, DeviceState::Mounted { .. })
            {
                d.state = DeviceState::SafeToRemove;
            }
            d
        })
        .collect()
}

struct Shared {
    over: Mutex<Overlay>,
    last: Mutex<Vec<Device>>,
    feeds: Mutex<Vec<alder_fileops::events::Sender<DeviceEvent>>>,
}

/// The adapter. Not `Send`-bound by the port; create it on the thread that runs the main loop.
pub struct GioDevices {
    shared: Arc<Shared>,
    /// GIO frees its volume monitor, and with it every handler connected to it, when the last
    /// reference goes; this one keeps the signals coming for as long as the adapter lives.
    _monitor: gio::VolumeMonitor,
}

impl Default for GioDevices {
    fn default() -> Self {
        GioDevices::new()
    }
}

fn facts_of(volume: &gio::Volume, protected: &Protected) -> Facts {
    let key = ["uuid", "unix-device", "label"]
        .iter()
        .find_map(|kind| volume.identifier(kind).map(|s| s.to_string()))
        .unwrap_or_else(|| volume.name().to_string());
    let scheme = volume
        .activation_root()
        .map(|root| root.uri_scheme().map(|s| s.to_string()))
        .unwrap_or_default();
    let drive = volume.drive();
    let optical = drive.as_ref().is_some_and(|d| {
        d.icon()
            .to_string()
            .is_some_and(|i| i.to_string().contains("optical"))
    });
    let mounted = volume.get_mount().and_then(|mount| {
        let root = mount.root();
        let path = root.path()?;
        let info = root
            .query_filesystem_info("filesystem::size,filesystem::free", gio::Cancellable::NONE)
            .ok()?;
        Some((
            path,
            info.attribute_uint64("filesystem::size"),
            info.attribute_uint64("filesystem::free"),
        ))
    });
    let read_only = volume.get_mount().is_some_and(|m| {
        m.root()
            .query_filesystem_info("filesystem::readonly", gio::Cancellable::NONE)
            .is_ok_and(|i| i.boolean("filesystem::readonly"))
    });
    let held = protected.holds(
        volume.get_mount().and_then(|m| m.root().path()).as_deref(),
        volume.identifier("unix-device").as_deref(),
    );
    let ejectable = !held
        && (volume.can_eject()
            || drive
                .as_ref()
                .is_some_and(|d| d.can_eject() || d.can_stop())
            || volume.get_mount().is_some_and(|m| m.can_unmount()));
    Facts {
        key,
        label: volume.name().to_string(),
        scheme,
        optical,
        mounted,
        read_only,
        ejectable,
    }
}

impl GioDevices {
    pub fn new() -> GioDevices {
        GioDevices {
            _monitor: gio::VolumeMonitor::get(),
            shared: Arc::new(Shared {
                over: Mutex::new(Overlay::default()),
                last: Mutex::new(Vec::new()),
                feeds: Mutex::new(Vec::new()),
            }),
        }
    }

    fn snapshot(shared: &Shared) -> Vec<Device> {
        let monitor = gio::VolumeMonitor::get();
        let protected = Protected::read();
        let mut devices: Vec<Device> = monitor
            .volumes()
            .iter()
            // An ejected stick leaves its empty drive behind for a moment as a volume called
            // "Drive" (seen in the VM, #784); a drive with no medium is not a device to list.
            .filter(|v| {
                v.drive()
                    .is_none_or(|d| !(d.is_media_removable() && !d.has_media()))
            })
            .filter_map(|v| device_of(&facts_of(v, &protected)))
            .collect();
        devices.sort_by_key(|d| d.id);
        devices.dedup_by_key(|d| d.id);
        match shared.over.lock() {
            Ok(mut over) => overlay(devices, &mut over),
            Err(_poisoned) => devices,
        }
    }

    /// Takes a snapshot and sends the events that differ from the last one.
    fn refresh(shared: &Shared) {
        let now = GioDevices::snapshot(shared);
        let events = match shared.last.lock() {
            Ok(mut last) => {
                let events = diff(&last, &now);
                *last = now;
                events
            }
            Err(_poisoned) => return,
        };
        if let Ok(mut feeds) = shared.feeds.lock() {
            for event in events {
                feeds.retain(|f| f.send(event.clone()));
            }
        }
    }

    fn volume(&self, id: DeviceId) -> Result<gio::Volume, FsError> {
        let protected = Protected::read();
        gio::VolumeMonitor::get()
            .volumes()
            .into_iter()
            .find(|v| device_of(&facts_of(v, &protected)).is_some_and(|d| d.id == id))
            .ok_or(FsError::NoSuchDevice(id))
    }

    fn set_transient(&self, id: DeviceId, state: Option<DeviceState>) {
        if let Ok(mut over) = self.shared.over.lock() {
            match state {
                Some(s) => {
                    over.transient.insert(id, s);
                }
                None => {
                    over.transient.remove(&id);
                }
            }
        }
        GioDevices::refresh(&self.shared);
    }

    fn do_mount(&mut self, id: DeviceId, secret: Option<&Secret>) -> Result<(), FsError> {
        let volume = self.volume(id)?;
        if volume.get_mount().is_some() {
            return Ok(());
        }
        let facts = facts_of(&volume, &Protected::read());
        let kind = device_of(&facts).map(|d| d.kind);
        let asked = std::rc::Rc::new(std::cell::Cell::new(false));
        let op = gio::MountOperation::new();
        {
            let asked = asked.clone();
            let secret = secret.cloned();
            op.connect_ask_password(move |op, _msg, _user, _domain, _flags| {
                match &secret {
                    Some(s) if !asked.get() => {
                        op.set_password(Some(s.expose()));
                        op.reply(gio::MountOperationResult::Handled);
                    }
                    Some(_) | None => op.reply(gio::MountOperationResult::Aborted),
                }
                asked.set(true);
            });
        }
        self.set_transient(id, Some(DeviceState::Mounting));
        let result = glib::MainContext::default()
            .block_on(volume.mount_future(gio::MountMountFlags::NONE, Some(&op)));
        self.set_transient(id, None);
        match result {
            Ok(()) => Ok(()),
            Err(e) => Err(map_mount_error(&e, id, kind, asked.get(), secret.is_some())),
        }
    }
}

/// Why a mount failed, in the port's words.
pub fn map_mount_error(
    error: &glib::Error,
    id: DeviceId,
    kind: Option<DeviceKind>,
    asked_password: bool,
    gave_password: bool,
) -> FsError {
    let phone = matches!(kind, Some(DeviceKind::Phone | DeviceKind::Camera));
    let text = error.message().to_lowercase();
    match error.kind::<gio::IOErrorEnum>() {
        _ if asked_password && !gave_password => FsError::NeedsPassword(id),
        _ if asked_password => FsError::WrongPassword(id),
        _ if phone && (text.contains("lock") || text.contains("unlock")) => {
            FsError::DeviceLocked(id)
        }
        Some(gio::IOErrorEnum::NotSupported) => FsError::NotSupportedHere(id),
        Some(gio::IOErrorEnum::Busy) => FsError::DeviceBusy(id),
        _ if text.contains("luks") || text.contains("crypto") => FsError::NotSupportedHere(id),
        Some(gio::IOErrorEnum::PermissionDenied) if phone => FsError::DeviceLocked(id),
        Some(_) | None => FsError::Io,
    }
}

impl Devices for GioDevices {
    fn devices(&self) -> Result<Vec<Device>, FsError> {
        Ok(GioDevices::snapshot(&self.shared))
    }

    fn mount(&mut self, id: DeviceId) -> Result<(), FsError> {
        self.do_mount(id, None)
    }

    fn mount_with(&mut self, id: DeviceId, secret: &Secret) -> Result<(), FsError> {
        self.do_mount(id, Some(secret))
    }

    fn eject(&mut self, id: DeviceId) -> Result<(), FsError> {
        let volume = self.volume(id)?;
        let device =
            device_of(&facts_of(&volume, &Protected::read())).ok_or(FsError::NoSuchDevice(id))?;
        if !device.ejectable {
            let mount = match device.state {
                DeviceState::Mounted { mount, .. } => mount,
                DeviceState::NotMounted
                | DeviceState::Mounting
                | DeviceState::Locked
                | DeviceState::Unmounting
                | DeviceState::SafeToRemove => alder_fileops::Path::root(),
            };
            return Err(FsError::PermissionDenied(mount));
        }
        self.set_transient(id, Some(DeviceState::Unmounting));
        let ctx = glib::MainContext::default();
        let none = gio::MountOperation::NONE;
        let flags = gio::MountUnmountFlags::NONE;
        // Eject the drive if there is one that can, else the volume, else just unmount.
        let result = if let Some(drive) = volume.drive().filter(|d| d.can_eject()) {
            ctx.block_on(drive.eject_with_operation_future(flags, none))
        } else if volume.can_eject() {
            ctx.block_on(volume.eject_with_operation_future(flags, none))
        } else if let Some(mount) = volume.get_mount() {
            ctx.block_on(mount.unmount_with_operation_future(flags, none))
        } else {
            Ok(())
        };
        match result {
            Ok(()) => {
                // Only now, after the future resolved without error, is it safe to remove.
                if let Ok(mut over) = self.shared.over.lock() {
                    over.ejected.insert(id);
                    over.transient.remove(&id);
                }
                GioDevices::refresh(&self.shared);
                Ok(())
            }
            Err(e) => {
                self.set_transient(id, None);
                Err(match e.kind::<gio::IOErrorEnum>() {
                    Some(gio::IOErrorEnum::Busy) => FsError::DeviceBusy(id),
                    Some(_) | None => FsError::Io,
                })
            }
        }
    }

    fn subscribe(&mut self) -> Result<Feed<DeviceEvent>, FsError> {
        let alive = Arc::new(AtomicBool::new(true));
        struct Gone(Arc<AtomicBool>);
        impl Drop for Gone {
            fn drop(&mut self) {
                self.0.store(false, Ordering::SeqCst);
            }
        }
        let (sender, feed) = Feed::channel_guarded(Some(Box::new(Gone(alive.clone()))));
        if let Ok(mut last) = self.shared.last.lock()
            && last.is_empty()
        {
            *last = GioDevices::snapshot(&self.shared);
        }
        if let Ok(mut feeds) = self.shared.feeds.lock() {
            feeds.push(sender);
        }
        let monitor = gio::VolumeMonitor::get();
        let ids: std::rc::Rc<std::cell::RefCell<Vec<glib::SignalHandlerId>>> =
            std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        macro_rules! on {
            ($connect:ident) => {{
                let (shared, alive, held) = (self.shared.clone(), alive.clone(), ids.clone());
                let id = monitor.$connect(move |m, _| {
                    if alive.load(Ordering::SeqCst) {
                        GioDevices::refresh(&shared);
                    } else {
                        let drained: Vec<_> = held.borrow_mut().drain(..).collect();
                        for id in drained {
                            m.disconnect(id);
                        }
                    }
                });
                ids.borrow_mut().push(id);
            }};
        }
        on!(connect_volume_added);
        on!(connect_volume_removed);
        on!(connect_volume_changed);
        on!(connect_mount_added);
        on!(connect_mount_removed);
        on!(connect_mount_changed);
        on!(connect_drive_connected);
        on!(connect_drive_disconnected);
        on!(connect_drive_changed);
        Ok(feed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(key: &str, scheme: Option<&str>, mounted: bool) -> Facts {
        Facts {
            key: key.to_owned(),
            label: key.to_owned(),
            scheme: scheme.map(str::to_owned),
            optical: false,
            mounted: mounted.then(|| (format!("/run/media/me/{key}").into(), 1000, 400)),
            read_only: false,
            ejectable: true,
        }
    }

    fn dev(f: &Facts) -> Device {
        device_of(f).unwrap()
    }

    /// A recorded sequence of snapshots: a stick is plugged in and mounted, a phone appears
    /// locked and then unlocks, the stick is ejected and pulled out.
    #[test]
    fn a_recorded_sequence_gives_the_events_of_the_contract() {
        let stick = facts("STICK", None, true);
        let phone_locked = facts("pixel", Some("mtp"), false);
        let phone_open = facts("pixel", Some("mtp"), true);
        let t0: Vec<Device> = vec![];
        let t1 = vec![dev(&stick)];
        let t2 = vec![dev(&stick), dev(&phone_locked)];
        let t3 = vec![dev(&stick), dev(&phone_open)];
        let t4 = vec![dev(&phone_open)];
        assert!(
            matches!(diff(&t0, &t1).as_slice(), [DeviceEvent::Added(d)] if d.label.as_str() == "STICK")
        );
        let added = diff(&t1, &t2);
        assert!(
            matches!(added.as_slice(), [DeviceEvent::Added(d)] if d.state == DeviceState::Locked && d.access == DeviceAccess::CopyOnly && d.kind == DeviceKind::Phone)
        );
        // Unlocked: by itself, one Changed to Mounted.
        let unlocked = diff(&t2, &t3);
        assert!(
            matches!(unlocked.as_slice(), [DeviceEvent::Changed(d)] if matches!(d.state, DeviceState::Mounted { .. }))
        );
        // Pulled out while mounted.
        let removed = diff(&t3, &t4);
        assert_eq!(
            removed,
            vec![DeviceEvent::Removed {
                id: dev(&stick).id,
                was_mounted: true
            }]
        );
        assert!(diff(&t4, &t4).is_empty());
    }

    #[test]
    fn a_stick_is_a_drive_a_disc_is_read_only_and_free_space_is_bounded() {
        let mut f = facts("DISC", None, true);
        f.optical = true;
        f.mounted = Some(("/run/media/me/DISC".into(), 700, 900));
        let d = dev(&f);
        assert_eq!(
            (d.kind, d.access),
            (DeviceKind::Disc, DeviceAccess::ReadOnly)
        );
        assert!(matches!(d.state, DeviceState::Mounted { total, free, .. } if free <= total));
        let camera = dev(&facts("cam", Some("gphoto2"), false));
        assert_eq!(
            (camera.kind, camera.state),
            (DeviceKind::Camera, DeviceState::Locked)
        );
    }

    #[test]
    fn safe_to_remove_only_for_what_this_adapter_ejected_and_only_while_listed() {
        let f = facts("STICK", None, false);
        let d = dev(&f);
        let mut over = Overlay::default();
        assert_eq!(
            overlay(vec![d.clone()], &mut over)[0].state,
            DeviceState::NotMounted
        );
        over.ejected.insert(d.id);
        assert_eq!(
            overlay(vec![d.clone()], &mut over)[0].state,
            DeviceState::SafeToRemove
        );
        // Mounted again by the person: no longer safe to remove.
        let mounted = dev(&facts("STICK", None, true));
        assert!(matches!(
            overlay(vec![mounted], &mut over)[0].state,
            DeviceState::Mounted { .. }
        ));
        // Pulled out: forgotten.
        overlay(vec![], &mut over);
        assert!(over.ejected.is_empty());
        over.transient.insert(d.id, DeviceState::Mounting);
        assert_eq!(overlay(vec![d], &mut over)[0].state, DeviceState::Mounting);
    }

    #[test]
    fn mount_errors_say_why() {
        let id = DeviceId::new(1);
        let err = |k: gio::IOErrorEnum, m: &str| glib::Error::new(k, m);
        assert_eq!(
            map_mount_error(&err(gio::IOErrorEnum::Failed, "x"), id, None, true, false),
            FsError::NeedsPassword(id)
        );
        assert_eq!(
            map_mount_error(&err(gio::IOErrorEnum::Failed, "x"), id, None, true, true),
            FsError::WrongPassword(id)
        );
        assert_eq!(
            map_mount_error(
                &err(gio::IOErrorEnum::Failed, "Device is locked"),
                id,
                Some(DeviceKind::Phone),
                false,
                false
            ),
            FsError::DeviceLocked(id)
        );
        assert_eq!(
            map_mount_error(
                &err(gio::IOErrorEnum::Failed, "unknown crypto_LUKS"),
                id,
                Some(DeviceKind::Drive),
                false,
                false
            ),
            FsError::NotSupportedHere(id)
        );
        assert_eq!(
            map_mount_error(&err(gio::IOErrorEnum::Busy, "x"), id, None, false, false),
            FsError::DeviceBusy(id)
        );
    }
}
