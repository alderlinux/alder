use std::fs;
use std::os::unix::fs::symlink;

use super::*;

/// A sysfs with a system disk `sda` (ESP and a LUKS partition opened as
/// `dm-0`, plus a spare partition) and a stick `sdb` with a LUKS partition of
/// its own as `dm-1`.
fn sysfs() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let sys = dir.path();
    fs::create_dir_all(sys.join("class/block")).unwrap();
    fs::create_dir_all(sys.join("dev/block")).unwrap();
    let add = |path: &str, number: &str, partition: bool, below: &[&str]| {
        let real = sys.join("devices").join(path);
        fs::create_dir_all(real.join("slaves")).unwrap();
        if partition {
            fs::write(real.join("partition"), "1").unwrap();
        }
        for name in below {
            fs::write(real.join("slaves").join(name), "").unwrap();
        }
        let name = real.file_name().unwrap().to_owned();
        symlink(&real, sys.join("class/block").join(name)).unwrap();
        symlink(&real, sys.join("dev/block").join(number)).unwrap();
    };
    add("sda", "8:0", false, &[]);
    add("sda/sda1", "8:1", true, &[]);
    add("sda/sda2", "8:2", true, &[]);
    add("sda/sda3", "8:3", true, &[]);
    add("dm-0", "253:0", false, &["sda2"]);
    add("sdb", "8:16", false, &[]);
    add("sdb/sdb1", "8:17", true, &[]);
    add("sdb/sdb2", "8:18", true, &[]);
    add("dm-1", "253:1", false, &["sdb1"]);
    dir
}

fn mount(number: &str, at: &str, source: &str) -> String {
    format!("30 1 {number} / {at} rw,relatime shared:1 - btrfs {source} rw\n")
}

/// The installed layout: btrfs on LUKS, `/var/home` a subvolume of it.
fn installed() -> String {
    [
        "1 0 0:30 / / ro - overlay composefs ro\n".to_owned(),
        mount("0:40", "/sysroot", "/dev/dm-0"),
        mount("0:40", "/var/home", "/dev/dm-0"),
        mount("8:1", "/boot/efi", "/dev/sda1"),
    ]
    .concat()
}

fn protected(table: &str, sys: &Path) -> Protected {
    Protected::of(table, Some(Path::new("/var/home/ada")), sys)
}

#[test]
fn every_partition_of_the_system_disk_is_held_through_luks() {
    let dir = sysfs();
    let p = protected(&installed(), dir.path());
    for node in [
        "/dev/sda",
        "/dev/sda1",
        "/dev/sda2",
        "/dev/sda3",
        "/dev/dm-0",
    ] {
        assert!(p.holds(None, Some(node)), "{node}");
    }
    for at in [
        "/sysroot",
        "/sysroot/boot/efi",
        "/boot",
        "/var",
        "/var/home",
    ] {
        assert!(p.holds(Some(Path::new(at)), None), "{at}");
    }
}

#[test]
fn a_stick_stays_ejectable_plain_or_encrypted() {
    let dir = sysfs();
    let p = protected(&installed(), dir.path());
    for node in ["/dev/sdb", "/dev/sdb2", "/dev/dm-1"] {
        assert!(
            !p.holds(Some(Path::new("/run/media/ada/S")), Some(node)),
            "{node}"
        );
    }
    // A share or a phone has no device.
    assert!(!p.holds(Some(Path::new("/run/media/ada/S")), None));
}

#[test]
fn a_disk_holding_home_or_a_critical_mount_is_held() {
    let dir = sysfs();
    let home_elsewhere = installed() + &mount("253:1", "/data", "/dev/mapper/x");
    let p = Protected::of(&home_elsewhere, Some(Path::new("/data/ada")), dir.path());
    assert!(p.holds(None, Some("/dev/sdb2")));
}

#[test]
fn a_btrfs_over_two_disks_holds_both() {
    let dir = sysfs();
    let members = dir.path().join("fs/btrfs/uuid/devices");
    fs::create_dir_all(&members).unwrap();
    fs::write(members.join("dm-0"), "").unwrap();
    fs::write(members.join("sdb2"), "").unwrap();
    let p = protected(&installed(), dir.path());
    assert!(p.holds(None, Some("/dev/sdb1")));
}

#[test]
fn an_unreadable_mount_table_holds_everything() {
    let dir = sysfs();
    assert!(protected("", dir.path()).holds(None, Some("/dev/sdb2")));
}

#[test]
fn spaces_in_a_mount_point_are_read() {
    assert_eq!(
        unescape(r"/run/media/ada/My\040Stick"),
        "/run/media/ada/My Stick"
    );
}
