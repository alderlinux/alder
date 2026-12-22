//! [`Volumes`] over the kernel's mount table (named assumption 8).

use alder_fileops::{FsError, Name, Size, Volume, VolumeId, Volumes};
use gio::prelude::*;

use crate::convert;
use crate::fs::GioFs;
use crate::system::Protected;

fn fnv(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn id_of(mount: &str) -> VolumeId {
    VolumeId::new(fnv(mount))
}

impl Volumes for GioFs {
    fn volumes(&self) -> Result<Vec<Volume>, FsError> {
        let (mounts, _) = gio_unix::MountEntry::mounts();
        let protected = Protected::read();
        let mut volumes = Vec::new();
        for mount in mounts {
            let top = mount.mount_path();
            let device = mount.device_path();
            let user_visible = !mount.is_system_internal()
                || top == std::path::Path::new("/")
                || device.starts_with("/dev/");
            if !user_visible {
                continue;
            }
            let Some(mount_path) = convert::path_of(&top) else {
                continue;
            };
            let info = convert::file(&mount_path)
                .query_filesystem_info("filesystem::size,filesystem::free", self.token());
            let Ok(info) = info else { continue };
            let total = info.attribute_uint64("filesystem::size");
            let free = info.attribute_uint64("filesystem::free").min(total);
            // A volume whose name is not a valid name is shown as "Volume".
            let label = match Name::new(mount.guess_name().as_str()) {
                Ok(name) => name,
                Err(_unnamed) => match Name::new("Volume") {
                    Ok(name) => name,
                    Err(_impossible) => return Err(FsError::Io),
                },
            };
            volumes.push(Volume {
                id: id_of(&top.to_string_lossy()),
                label,
                mount: mount_path,
                total: Size::new(total),
                free: Size::new(free),
                ejectable: !mount.is_system_internal()
                    && !protected.holds(Some(&top), device.to_str()),
            });
        }
        volumes.sort_by_key(|v| v.id);
        volumes.dedup_by_key(|v| v.id);
        Ok(volumes)
    }

    fn eject(&mut self, id: VolumeId) -> Result<(), FsError> {
        let listed = self.volumes()?;
        let Some(volume) = listed.iter().find(|v| v.id == id) else {
            return Err(FsError::NoSuchVolume(id));
        };
        if !volume.ejectable {
            return Err(FsError::PermissionDenied(volume.mount.clone()));
        }
        let root = convert::file(&volume.mount);
        let monitor = gio::VolumeMonitor::get();
        let Some(mount) = monitor.mounts().into_iter().find(|m| m.root().equal(&root)) else {
            return Err(FsError::NoSuchVolume(id));
        };
        let context = glib::MainContext::default();
        let result = context.block_on(mount.unmount_with_operation_future(
            gio::MountUnmountFlags::NONE,
            gio::MountOperation::NONE,
        ));
        match result {
            Ok(()) => Ok(()),
            Err(e) => Err(match e.kind::<gio::IOErrorEnum>() {
                Some(gio::IOErrorEnum::Busy) => FsError::Busy(id),
                Some(_) | None => crate::error::map(&e, &volume.mount),
            }),
        }
    }
}
