//! `MemFs`'s devices (#782): drives, phones and discs that can be plugged in, mounted, unlocked,
//! ejected and pulled out, scripted from a test.
//!
//! A device's files live under its mount while it is mounted and in `stash` while it is not, so
//! "every path below its mount answers `NotFound`" holds by construction. A mounted device has a
//! [`VolumeRec`] too, so [`Volumes`](crate::Volumes) lists the mounted subset, free space and the
//! Trash follow the mount, and ejecting by volume goes through the device.
//!
//! "Unsynced" is tracked for devices only: a write below a device's mount is unsynced until
//! `sync` is called on that path, and an eject with anything unsynced is `DeviceBusy` (F16).
//! `ReadOnly` and `CopyOnly` devices are reported as such and make their mount folder not
//! writable (`can_write`); the fake does not refuse the writes themselves.

use std::collections::BTreeMap;

use super::{BuildError, Content, FileSpec, MemFs, MemFsBuilder, Meta, Node, TrashRec, VolumeRec};
use crate::devices::{
    Device, DeviceAccess, DeviceEvent, DeviceId, DeviceKind, DeviceState, Devices, Secret,
};
use crate::events::Feed;
use crate::{EntryKind, FsError, Mtime, Name, Path, Size, TrashId, VolumeId};

/// A device in a literal description, or about to be plugged in.
#[derive(Clone, Debug)]
pub struct DeviceSpec {
    label: String,
    kind: DeviceKind,
    total: Size,
    mount: Option<String>,
    files: Vec<(String, FileSpec)>,
    mounted: bool,
    locked: bool,
    password: Option<String>,
    encrypted: bool,
    ejectable: bool,
    access: DeviceAccess,
    busy: bool,
}

impl DeviceSpec {
    /// A drive of `total` bytes, not mounted, mountable at `/run/media/me/<label>`, ejectable and
    /// read-write.
    pub fn new(label: &str, kind: DeviceKind, total: Size) -> DeviceSpec {
        DeviceSpec {
            label: label.to_owned(),
            kind,
            total,
            mount: None,
            files: Vec::new(),
            mounted: false,
            locked: false,
            password: None,
            encrypted: false,
            ejectable: true,
            access: DeviceAccess::ReadWrite,
            busy: false,
        }
    }

    /// A phone: copy-only, locked until [`MemFs::unlock`].
    pub fn phone(label: &str) -> DeviceSpec {
        let mut spec = DeviceSpec::new(label, DeviceKind::Phone, Size::new(64_000_000_000));
        spec.access = DeviceAccess::CopyOnly;
        spec.locked = true;
        spec
    }

    /// A file below the mount (`path` is relative to it, like `DCIM/a.jpg`).
    pub fn file(mut self, path: &str, spec: FileSpec) -> DeviceSpec {
        self.files.push((path.to_owned(), spec));
        self
    }

    pub fn mounted(mut self) -> DeviceSpec {
        self.mounted = true;
        self
    }

    pub fn locked(mut self) -> DeviceSpec {
        self.locked = true;
        self
    }

    /// Mounting asks for this password first.
    pub fn password(mut self, password: &str) -> DeviceSpec {
        self.password = Some(password.to_owned());
        self
    }

    /// An encrypted drive: mounting says it is not supported here.
    pub fn encrypted(mut self) -> DeviceSpec {
        self.encrypted = true;
        self
    }

    pub fn not_ejectable(mut self) -> DeviceSpec {
        self.ejectable = false;
        self
    }

    pub fn access(mut self, access: DeviceAccess) -> DeviceSpec {
        self.access = access;
        self
    }

    /// Work is in flight on it: eject answers `DeviceBusy` until [`MemFs::set_busy`] says otherwise.
    pub fn busy(mut self) -> DeviceSpec {
        self.busy = true;
        self
    }

    pub fn at(mut self, mount: &str) -> DeviceSpec {
        self.mount = Some(mount.to_owned());
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Life {
    NotMounted,
    Locked,
    Mounted,
    SafeToRemove,
}

#[derive(Clone, Debug)]
pub(super) struct DeviceRec {
    id: DeviceId,
    volume: VolumeId,
    label: Name,
    kind: DeviceKind,
    total: Size,
    mount: Path,
    ejectable: bool,
    access: DeviceAccess,
    life: Life,
    /// The password still to be given, if one was asked for.
    password: Option<String>,
    encrypted: bool,
    busy: bool,
    stash: BTreeMap<Path, Node>,
    trash_stash: Vec<(TrashId, TrashRec)>,
}

impl MemFs {
    fn device_index(&self, id: DeviceId) -> Result<usize, FsError> {
        self.devices
            .iter()
            .position(|d| d.id == id)
            .ok_or(FsError::NoSuchDevice(id))
    }

    fn device_view(&self, rec: &DeviceRec, state: Option<DeviceState>) -> Device {
        let state = state.unwrap_or_else(|| match rec.life {
            Life::NotMounted => DeviceState::NotMounted,
            Life::Locked => DeviceState::Locked,
            Life::SafeToRemove => DeviceState::SafeToRemove,
            Life::Mounted => {
                let free = self
                    .volumes
                    .iter()
                    .find(|v| v.id == rec.volume)
                    .map_or(Size::new(0), |v| self.volume_view(v).free);
                DeviceState::Mounted {
                    mount: rec.mount.clone(),
                    total: rec.total,
                    free,
                }
            }
        });
        Device {
            id: rec.id,
            label: rec.label.clone(),
            kind: rec.kind,
            state,
            ejectable: rec.ejectable,
            access: rec.access,
        }
    }

    fn folder_node(&mut self) -> Result<Node, BuildError> {
        Ok(Node {
            id: self.fresh_id()?,
            kind: EntryKind::Folder,
            content: Content::Data(Vec::new()),
            mtime: Mtime::new(0),
            meta: Meta::new(EntryKind::Folder, Mtime::new(0)),
        })
    }

    fn publish_device(&mut self, event: DeviceEvent) {
        self.device_feeds.retain(|feed| feed.send(event.clone()));
    }

    /// The device now mounted under `path`, if any.
    fn device_holding(&self, path: &Path) -> Option<usize> {
        self.devices
            .iter()
            .position(|d| d.life == Life::Mounted && path.starts_with(&d.mount))
    }

    fn add_device(&mut self, spec: DeviceSpec) -> Result<DeviceId, BuildError> {
        let label = Name::new(&spec.label).map_err(BuildError::BadPath)?;
        let mount = Path::parse(
            &spec
                .mount
                .clone()
                .unwrap_or_else(|| format!("/run/media/me/{}", spec.label)),
        )
        .map_err(BuildError::BadPath)?;
        let id = DeviceId::new(self.next_device);
        self.next_device = self
            .next_device
            .checked_add(1)
            .ok_or(BuildError::Exhausted)?;
        let volume = VolumeId::new(self.next_volume);
        self.next_volume = self
            .next_volume
            .checked_add(1)
            .ok_or(BuildError::Exhausted)?;
        let mut stash = BTreeMap::new();
        stash.insert(mount.clone(), self.folder_node()?);
        for (rel, file) in &spec.files {
            let path = Path::parse(&format!("{mount}/{rel}")).map_err(BuildError::BadPath)?;
            let mut at = path.parent();
            while let Some(dir) = at {
                if dir.is_below(&mount) && !stash.contains_key(&dir) {
                    stash.insert(dir.clone(), self.folder_node()?);
                }
                at = dir.parent();
            }
            let node_id = self.fresh_id()?;
            stash.insert(
                path,
                Node {
                    id: node_id,
                    kind: EntryKind::File,
                    content: file.content.clone(),
                    mtime: file.mtime,
                    meta: Meta::new(EntryKind::File, file.mtime),
                },
            );
        }
        self.devices.push(DeviceRec {
            id,
            volume,
            label,
            kind: spec.kind,
            total: spec.total,
            mount,
            ejectable: spec.ejectable,
            access: spec.access,
            life: if spec.locked {
                Life::Locked
            } else {
                Life::NotMounted
            },
            password: spec.password,
            encrypted: spec.encrypted,
            busy: spec.busy,
            stash,
            trash_stash: Vec::new(),
        });
        if spec.mounted && !spec.locked {
            let idx = self.devices.len().saturating_sub(1);
            self.attach(idx)?;
        }
        Ok(id)
    }

    /// Brings the device's files under its mount and lists its volume.
    fn attach(&mut self, idx: usize) -> Result<(), FsError> {
        let Some(rec) = self.devices.get_mut(idx) else {
            return Err(FsError::Io);
        };
        let stash = std::mem::take(&mut rec.stash);
        let trash = std::mem::take(&mut rec.trash_stash);
        let mount = rec.mount.clone();
        let (volume, label, total, ejectable, access, busy) = (
            rec.volume,
            rec.label.clone(),
            rec.total,
            rec.ejectable,
            rec.access,
            rec.busy,
        );
        rec.life = Life::Mounted;
        if let Some(parent) = mount.parent() {
            MemFsBuilder::ensure_folder(self, &parent).map_err(|e| match e {
                BuildError::BadPath(_)
                | BuildError::Conflict(_)
                | BuildError::Missing(_)
                | BuildError::Exhausted => FsError::Io,
            })?;
        }
        for (path, mut node) in stash {
            if path == mount && access != DeviceAccess::ReadWrite {
                node.meta.read_only = true;
            }
            self.nodes.insert(path, node);
        }
        for (id, rec) in trash {
            self.trash.insert(id, rec);
        }
        self.volumes.push(VolumeRec {
            id: volume,
            label,
            mount,
            total,
            ejectable,
            has_trash: true,
            busy,
        });
        Ok(())
    }

    /// Takes the device's files out from under its mount, keeping them for a later mount.
    fn detach(&mut self, idx: usize, keep: bool) {
        let Some(rec) = self.devices.get(idx) else {
            return;
        };
        let (mount, volume) = (rec.mount.clone(), rec.volume);
        let below: Vec<Path> = self
            .nodes
            .keys()
            .filter(|p| p.starts_with(&mount))
            .cloned()
            .collect();
        let mut stash = BTreeMap::new();
        for path in below {
            if let Some(node) = self.nodes.remove(&path) {
                stash.insert(path, node);
            }
        }
        let trashed: Vec<TrashId> = self
            .trash
            .iter()
            .filter(|(_, t)| t.original.is_below(&mount))
            .map(|(id, _)| *id)
            .collect();
        let mut trash_stash = Vec::new();
        for id in trashed {
            if let Some(t) = self.trash.remove(&id) {
                trash_stash.push((id, t));
            }
        }
        self.volumes.retain(|v| v.id != volume);
        self.unsynced.retain(|p| !p.starts_with(&mount));
        if keep && let Some(rec) = self.devices.get_mut(idx) {
            rec.stash = stash;
            rec.trash_stash = trash_stash;
        }
    }

    fn finish_mount(&mut self, idx: usize) -> Result<(), FsError> {
        self.begin_effect()?;
        let Some(rec) = self.devices.get(idx) else {
            return Err(FsError::Io);
        };
        let view = self.device_view(rec, Some(DeviceState::Mounting));
        self.publish_device(DeviceEvent::Changed(view));
        self.attach(idx)?;
        if let Some(rec) = self.devices.get(idx) {
            let mounted = self.device_view(rec, None);
            self.publish_device(DeviceEvent::Changed(mounted));
        }
        Ok(())
    }

    /// Script: a device is plugged in. Announces [`DeviceEvent::Added`].
    pub fn plug_in(&mut self, spec: DeviceSpec) -> Result<DeviceId, BuildError> {
        let id = self.add_device(spec)?;
        if let Some(rec) = self.devices.iter().find(|d| d.id == id) {
            let view = self.device_view(rec, None);
            self.publish_device(DeviceEvent::Added(view));
        }
        Ok(id)
    }

    /// Script: a phone is unlocked (or set to transfer files). It mounts by itself, as events.
    pub fn unlock(&mut self, id: DeviceId) -> Result<(), FsError> {
        let idx = self.device_index(id)?;
        if self
            .devices
            .get(idx)
            .is_some_and(|d| d.life == Life::Locked)
        {
            if let Some(rec) = self.devices.get_mut(idx) {
                rec.life = Life::NotMounted;
            }
            self.as_another_program(|fs| fs.finish_mount(idx))?;
        }
        Ok(())
    }

    /// Script: the device is pulled out, mounted or not. Every path below its mount answers
    /// `NotFound` from then on.
    pub fn pull_out(&mut self, id: DeviceId) -> Result<(), FsError> {
        let idx = self.device_index(id)?;
        let (was_mounted, mount) = self
            .devices
            .get(idx)
            .map(|d| (d.life == Life::Mounted, d.mount.clone()))
            .ok_or(FsError::NoSuchDevice(id))?;
        self.detach(idx, false);
        self.devices.remove(idx);
        if was_mounted {
            self.announce(crate::Change::PlaceGone { place: mount });
        }
        self.publish_device(DeviceEvent::Removed { id, was_mounted });
        Ok(())
    }

    /// Script: work is (or is no longer) in flight on the device, as the job machine's would be.
    pub fn set_busy(&mut self, id: DeviceId, busy: bool) -> Result<(), FsError> {
        let idx = self.device_index(id)?;
        if let Some(rec) = self.devices.get_mut(idx) {
            rec.busy = busy;
            let volume = rec.volume;
            if let Some(v) = self.volumes.iter_mut().find(|v| v.id == volume) {
                v.busy = busy;
            }
        }
        Ok(())
    }

    /// The device that owns this volume, if it is one.
    pub(super) fn device_of_volume(&self, volume: VolumeId) -> Option<DeviceId> {
        self.devices
            .iter()
            .find(|d| d.volume == volume)
            .map(|d| d.id)
    }

    /// Notes that a file or folder below a device's mount exists only in memory until synced.
    pub(super) fn note_volatile(&mut self, path: &Path) {
        if self.device_holding(path).is_some() {
            self.volatile.insert(path.clone());
        }
    }

    /// Script: the power fails. Everything created below a device's mount and not made durable
    /// with `sync` is gone, folders last; what was synced stays. Faults are cleared (the
    /// "reboot"), and nothing is announced.
    pub fn power_loss(&mut self) {
        self.fault = super::Fault::None;
        let mut lost: Vec<Path> = std::mem::take(&mut self.volatile).into_iter().collect();
        lost.sort_by_key(|p| std::cmp::Reverse(p.to_string().len()));
        for path in lost {
            self.nodes.remove(&path);
            self.unsynced.remove(&path);
        }
    }

    /// Notes that something below a device's mount was written and is not yet synced.
    pub(super) fn note_unsynced(&mut self, path: &Path) {
        if self.device_holding(path).is_some() {
            self.unsynced.insert(path.clone());
        }
    }
}

impl Devices for MemFs {
    fn devices(&self) -> Result<Vec<Device>, FsError> {
        let mut out: Vec<Device> = self
            .devices
            .iter()
            .map(|d| self.device_view(d, None))
            .collect();
        out.sort_by_key(|d| d.id);
        Ok(out)
    }

    fn mount(&mut self, id: DeviceId) -> Result<(), FsError> {
        let idx = self.device_index(id)?;
        let Some(rec) = self.devices.get(idx) else {
            return Err(FsError::NoSuchDevice(id));
        };
        match rec.life {
            Life::Mounted => return Ok(()),
            Life::Locked => return Err(FsError::DeviceLocked(id)),
            Life::NotMounted | Life::SafeToRemove => {}
        }
        if rec.encrypted {
            return Err(FsError::NotSupportedHere(id));
        }
        if rec.password.is_some() {
            return Err(FsError::NeedsPassword(id));
        }
        self.finish_mount(idx)
    }

    fn mount_with(&mut self, id: DeviceId, secret: &Secret) -> Result<(), FsError> {
        let idx = self.device_index(id)?;
        if let Some(rec) = self.devices.get(idx)
            && rec.life != Life::Locked
            && !rec.encrypted
            && rec
                .password
                .as_deref()
                .is_some_and(|p| p != secret.expose())
        {
            return Err(FsError::WrongPassword(id));
        }
        if let Some(rec) = self.devices.get_mut(idx)
            && rec.life != Life::Locked
            && !rec.encrypted
        {
            rec.password = None;
        }
        self.mount(id)
    }

    fn eject(&mut self, id: DeviceId) -> Result<(), FsError> {
        let idx = self.device_index(id)?;
        let Some(rec) = self.devices.get(idx) else {
            return Err(FsError::NoSuchDevice(id));
        };
        if !rec.ejectable {
            return Err(FsError::PermissionDenied(rec.mount.clone()));
        }
        match rec.life {
            Life::SafeToRemove => return Ok(()),
            Life::NotMounted | Life::Locked => {
                self.begin_effect()?;
                if let Some(rec) = self.devices.get_mut(idx) {
                    rec.life = Life::SafeToRemove;
                }
            }
            Life::Mounted => {
                let dirty = self.unsynced.iter().any(|p| p.starts_with(&rec.mount));
                if rec.busy || dirty {
                    return Err(FsError::DeviceBusy(id));
                }
                self.begin_effect()?;
                if let Some(rec) = self.devices.get(idx) {
                    let view = self.device_view(rec, Some(DeviceState::Unmounting));
                    self.publish_device(DeviceEvent::Changed(view));
                }
                let mount = self.devices.get(idx).map(|d| d.mount.clone());
                self.detach(idx, true);
                if let Some(rec) = self.devices.get_mut(idx) {
                    rec.life = Life::SafeToRemove;
                }
                if let Some(mount) = mount {
                    self.announce(crate::Change::PlaceGone { place: mount });
                }
            }
        }
        if let Some(rec) = self.devices.get(idx) {
            let view = self.device_view(rec, None);
            self.publish_device(DeviceEvent::Changed(view));
        }
        Ok(())
    }

    fn subscribe(&mut self) -> Result<Feed<DeviceEvent>, FsError> {
        let (sender, feed) = Feed::channel();
        self.device_feeds.push(sender);
        Ok(feed)
    }
}

impl MemFsBuilder {
    /// A device, plugged in at build time (mounted if the spec says so).
    pub fn device(self, spec: DeviceSpec) -> Self {
        self.step(|fs| fs.add_device(spec).map(|_| ()))
    }
}
