//! Which disks the running system and the home folder live on (#1429). Nothing
//! on such a disk may be offered for ejecting or unmounting: GIO calls the
//! image's `/sysroot` ejectable, and ejecting a drive takes every partition
//! with it.
//!
//! A mount is followed down to its disks through sysfs: a partition to its
//! disk, a device-mapper volume (LUKS, LVM) or md array to its members, and a
//! btrfs filesystem to all of its devices.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Mount points that are the system's own wherever their device is.
const SYSTEM: [&str; 11] = [
    "/",
    "/boot",
    "/boot/efi",
    "/efi",
    "/etc",
    "/usr",
    "/var",
    "/home",
    "/var/home",
    "/sysroot",
    // The medium a live system runs from.
    "/run/initramfs/live",
];

/// One line of `/proc/self/mountinfo`, as far as it matters here.
struct Line {
    number: String,
    at: PathBuf,
    source: String,
}

/// `\040` and friends, as the kernel writes spaces in a path.
fn unescape(field: &str) -> String {
    let mut out = String::new();
    let mut rest = field;
    while let Some((head, tail)) = rest.split_once('\\') {
        out.push_str(head);
        match tail.get(..3).and_then(|o| u8::from_str_radix(o, 8).ok()) {
            Some(byte) => {
                out.push(char::from(byte));
                rest = tail.get(3..).unwrap_or_default();
            }
            None => {
                out.push('\\');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

fn parse(table: &str) -> Vec<Line> {
    table
        .lines()
        .filter_map(|line| {
            let (before, after) = line.split_once(" - ")?;
            let mut fields = before.split(' ');
            let number = fields.nth(2)?.to_owned();
            let at = PathBuf::from(unescape(fields.nth(1)?));
            let source = unescape(after.split(' ').nth(1)?);
            Some(Line { number, at, source })
        })
        .collect()
}

/// The disks behind a block device name such as `dm-0` or `sda2`.
fn disks_of(sys: &Path, name: &str, depth: u8, out: &mut BTreeSet<String>) {
    let Ok(dir) = std::fs::canonicalize(sys.join("class/block").join(name)) else {
        return;
    };
    if depth < 8 {
        if dir.join("partition").exists()
            && let Some(disk) = dir.parent().and_then(Path::file_name)
        {
            disks_of(sys, &disk.to_string_lossy(), depth + 1, out);
            return;
        }
        let below: Vec<String> = std::fs::read_dir(dir.join("slaves"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        if !below.is_empty() {
            for name in below {
                disks_of(sys, &name, depth + 1, out);
            }
            return;
        }
    }
    out.insert(name.to_owned());
}

/// The kernel's name for a `/dev` node, following `/dev/mapper` and
/// `/dev/disk` links.
fn node_name(node: &str) -> Option<String> {
    if !node.starts_with("/dev/") {
        return None;
    }
    let real = std::fs::canonicalize(node).unwrap_or_else(|_| PathBuf::from(node));
    Some(real.file_name()?.to_string_lossy().into_owned())
}

/// What may not be ejected.
pub(crate) struct Protected {
    sys: PathBuf,
    disks: BTreeSet<String>,
    /// `false` when the mount table could not be read: then nothing is safe.
    known: bool,
}

impl Protected {
    pub(crate) fn read() -> Protected {
        let home = std::env::var_os("HOME").and_then(|h| std::fs::canonicalize(h).ok());
        let table = std::fs::read_to_string("/proc/self/mountinfo");
        Protected::of(
            table.as_deref().unwrap_or_default(),
            home.as_deref(),
            Path::new("/sys"),
        )
    }

    fn of(table: &str, home: Option<&Path>, sys: &Path) -> Protected {
        let lines = parse(table);
        let home_mount = home.and_then(|home| {
            lines
                .iter()
                .map(|l| l.at.as_path())
                .filter(|at| home.starts_with(at))
                .max_by_key(|at| at.components().count())
        });
        let mut disks = BTreeSet::new();
        for line in &lines {
            if !is_system(&line.at) && Some(line.at.as_path()) != home_mount {
                continue;
            }
            // btrfs has an anonymous device number (major 0), so its source
            // names the device instead.
            let name = if line.number.starts_with("0:") {
                node_name(&line.source)
            } else {
                std::fs::canonicalize(sys.join("dev/block").join(&line.number))
                    .ok()
                    .and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()))
                    .or_else(|| node_name(&line.source))
            };
            if let Some(name) = name {
                disks_of(sys, &name, 0, &mut disks);
            }
        }
        // A btrfs spread over several devices needs every one of them.
        for fs in std::fs::read_dir(sys.join("fs/btrfs"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let mut members = BTreeSet::new();
            for device in std::fs::read_dir(fs.path().join("devices"))
                .into_iter()
                .flatten()
                .flatten()
            {
                disks_of(sys, &device.file_name().to_string_lossy(), 0, &mut members);
            }
            if !members.is_disjoint(&disks) {
                disks.extend(members);
            }
        }
        Protected {
            sys: sys.to_owned(),
            disks,
            known: !lines.is_empty(),
        }
    }

    /// Whether the system depends on what is mounted at `at`, or on a disk
    /// behind the `/dev` node `device`.
    pub(crate) fn holds(&self, at: Option<&Path>, device: Option<&str>) -> bool {
        if !self.known || at.is_some_and(is_system) {
            return true;
        }
        let Some(name) = device.and_then(node_name) else {
            return false;
        };
        let mut behind = BTreeSet::new();
        disks_of(&self.sys, &name, 0, &mut behind);
        !behind.is_disjoint(&self.disks)
    }
}

fn is_system(at: &Path) -> bool {
    at.starts_with("/sysroot") || SYSTEM.iter().any(|s| at == Path::new(s))
}

#[cfg(test)]
#[path = "system_tests.rs"]
mod tests;
