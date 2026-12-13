//! Devices (#782) on `MemFs`, and F16.

use proptest::prelude::*;

use crate::devices::{DeviceAccess, DeviceEvent, DeviceKind, DeviceState, Devices, Secret};
use crate::{
    DeviceSpec, FileSpec, FsError, MemFs, Path, Properties, Size, Trash, Tree, VolumeId, Volumes,
    WriteMode,
};

fn p(text: &str) -> Path {
    Path::parse(text).unwrap()
}

fn stick() -> DeviceSpec {
    DeviceSpec::new("STICK", DeviceKind::Drive, Size::new(1_000_000))
        .file("DCIM/a.jpg", FileSpec::text("a"))
}

const MOUNT: &str = "/run/media/me/STICK";

#[test]
fn a_device_plugged_in_at_build_time_is_listed_in_a_stable_order() {
    let fs = MemFs::build()
        .device(stick().mounted())
        .device(
            DeviceSpec::new("DISC", DeviceKind::Disc, Size::new(700))
                .access(DeviceAccess::ReadOnly),
        )
        .device(DeviceSpec::phone("Pixel"))
        .finish()
        .unwrap();
    let all = fs.devices().unwrap();
    assert_eq!(
        all.iter().map(|d| d.label.as_str()).collect::<Vec<_>>(),
        ["STICK", "DISC", "Pixel"]
    );
    assert!(matches!(all[0].state, DeviceState::Mounted { .. }));
    assert_eq!(all[1].state, DeviceState::NotMounted);
    assert_eq!(all[2].state, DeviceState::Locked);
    assert_eq!(all[2].access, DeviceAccess::CopyOnly);
    // volumes() is the mounted subset.
    assert_eq!(fs.volumes().unwrap().len(), 1);
    assert_eq!(
        fs.stat(&p(&format!("{MOUNT}/DCIM/a.jpg"))).unwrap().size,
        Size::new(1)
    );
}

#[test]
fn a_copy_only_device_is_not_writable_and_encrypted_ones_say_so() {
    let mut fs = MemFs::build()
        .device(
            DeviceSpec::phone("Pixel")
                .at("/run/user/1000/gvfs/mtp:phone")
                .file("a", FileSpec::text("a")),
        )
        .device(stick().encrypted())
        .finish()
        .unwrap();
    let ids: Vec<_> = fs.devices().unwrap().iter().map(|d| d.id).collect();
    fs.unlock(ids[0]).unwrap();
    assert_eq!(fs.can_write(&p("/run/user/1000/gvfs/mtp:phone")), Ok(false));
    assert_eq!(
        Devices::mount(&mut fs, ids[1]),
        Err(FsError::NotSupportedHere(ids[1]))
    );
}

#[test]
fn ejecting_by_volume_goes_through_the_device() {
    let mut fs = MemFs::build().device(stick().mounted()).finish().unwrap();
    let vol = fs.volumes().unwrap()[0].id;
    Volumes::eject(&mut fs, vol).unwrap();
    assert_eq!(fs.devices().unwrap()[0].state, DeviceState::SafeToRemove);
    assert!(fs.volumes().unwrap().is_empty());
    assert_eq!(
        Volumes::eject(&mut fs, VolumeId::new(99)),
        Err(FsError::NoSuchVolume(VolumeId::new(99)))
    );
}

#[test]
fn a_device_remounted_brings_its_files_and_its_trash_back() {
    let mut fs = MemFs::build().device(stick().mounted()).finish().unwrap();
    let id = fs.devices().unwrap()[0].id;
    let file = p(&format!("{MOUNT}/DCIM/a.jpg"));
    fs.trash(&file).unwrap();
    Devices::eject(&mut fs, id).unwrap();
    assert_eq!(
        fs.count(),
        Ok(0),
        "its Trash is not listed while it is away"
    );
    Devices::mount(&mut fs, id).unwrap();
    assert_eq!(fs.count(), Ok(1));
}

#[test]
fn a_device_pulled_out_mid_copy_leaves_whole_files_and_every_source() {
    let mut fs = MemFs::build()
        .file("/home/me/a", FileSpec::text("aaaa"))
        .file("/home/me/b", FileSpec::text("bbbb"))
        .file("/home/me/c", FileSpec::text("cccc"))
        .device(stick().mounted())
        .finish()
        .unwrap();
    let id = fs.devices().unwrap()[0].id;
    let feed = fs.subscribe().unwrap();
    let mut failed = Vec::new();
    for (i, name) in ["a", "b", "c"].into_iter().enumerate() {
        if i == 1 {
            fs.pull_out(id).unwrap();
        }
        let data = fs.read(&p(&format!("/home/me/{name}"))).unwrap();
        let to = p(&format!("{MOUNT}/{name}"));
        if let Err(e) = fs.write(&to, &data, WriteMode::CreateNew) {
            failed.push(e);
        }
    }
    assert_eq!(
        failed,
        vec![FsError::NotFound(p(MOUNT)), FsError::NotFound(p(MOUNT)),]
    );
    for name in ["a", "b", "c"] {
        assert!(
            fs.stat(&p(&format!("/home/me/{name}"))).is_ok(),
            "a source was lost"
        );
    }
    assert_eq!(
        feed.drain(),
        vec![DeviceEvent::Removed {
            id,
            was_mounted: true
        }]
    );
}

#[test]
fn an_unmounted_device_pulled_out_is_not_a_mounted_one() {
    let mut fs = MemFs::build().device(stick()).finish().unwrap();
    let id = fs.devices().unwrap()[0].id;
    let feed = fs.subscribe().unwrap();
    fs.pull_out(id).unwrap();
    assert_eq!(
        feed.drain(),
        vec![DeviceEvent::Removed {
            id,
            was_mounted: false
        }]
    );
    assert!(fs.devices().unwrap().is_empty());
}

#[test]
fn a_secret_is_never_shown() {
    assert_eq!(format!("{:?}", Secret::new("hunter2")), "Secret(..)");
}

#[derive(Clone, Debug)]
enum Act {
    Mount,
    Write(u8),
    Sync(u8),
    Busy(bool),
    Eject,
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        Just(Act::Mount),
        (0..3u8).prop_map(Act::Write),
        (0..3u8).prop_map(Act::Sync),
        any::<bool>().prop_map(Act::Busy),
        Just(Act::Eject),
        Just(Act::Eject),
    ]
}

proptest! {
    /// F16: `SafeToRemove` is reached only by an `eject` that succeeded, and an eject succeeds
    /// only with nothing in flight and nothing written below the mount that is not synced.
    /// Whatever was synced is there when the device is mounted again.
    #[test]
    fn f16_eject_means_safe(acts in proptest::collection::vec(act(), 0..40)) {
        let mut fs = MemFs::build().device(stick().mounted()).finish().unwrap();
        let id = fs.devices().unwrap()[0].id;
        let mut mounted = true;
        let mut busy = false;
        let mut unsynced = std::collections::BTreeSet::new();
        let mut synced = std::collections::BTreeSet::new();
        let mut safe = false;
        for a in acts {
            match a {
                Act::Mount => {
                    prop_assert_eq!(Devices::mount(&mut fs, id), Ok(()));
                    mounted = true;
                    safe = false;
                }
                Act::Write(n) if mounted => {
                    let path = p(&format!("{MOUNT}/w{n}"));
                    fs.write(&path, b"w", WriteMode::Overwrite).unwrap();
                    unsynced.insert(n);
                    synced.remove(&n);
                }
                Act::Sync(n) if mounted => {
                    if unsynced.remove(&n) {
                        fs.sync(&p(&format!("{MOUNT}/w{n}"))).unwrap();
                        synced.insert(n);
                    }
                }
                Act::Busy(b) => {
                    fs.set_busy(id, b).unwrap();
                    busy = b;
                }
                Act::Eject => {
                    let result = Devices::eject(&mut fs, id);
                    if !mounted {
                        prop_assert_eq!(result, Ok(()));
                        safe = true;
                    } else if busy || !unsynced.is_empty() {
                        prop_assert_eq!(result, Err(FsError::DeviceBusy(id)));
                        let still = matches!(
                            fs.devices().unwrap()[0].state,
                            DeviceState::Mounted { .. }
                        );
                        prop_assert!(still, "a refused eject left it mounted");
                    } else {
                        prop_assert_eq!(result, Ok(()));
                        mounted = false;
                        safe = true;
                    }
                }
                _ => {}
            }
            let state = fs.devices().unwrap()[0].state.clone();
            prop_assert_eq!(state == DeviceState::SafeToRemove, safe);
            if !mounted {
                let gone = fs.stat(&p(&format!("{MOUNT}/DCIM/a.jpg"))).is_err();
                prop_assert!(gone, "paths below an unmounted device answer NotFound");
            }
        }
        // Everything synced before the last eject is still there after a mount.
        Devices::mount(&mut fs, id).unwrap();
        for n in synced {
            let there = fs.stat(&p(&format!("{MOUNT}/w{n}"))).is_ok();
            prop_assert!(there, "a synced write survives an eject");
        }
    }
}
