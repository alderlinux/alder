//! Window-scoped polling. The GIO pool owns all synchronous reads and
//! model work; at most one observation is in flight, even after slow I/O.
use std::collections::BTreeSet;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use alder_apps::Apps;
use alder_apps_gio::{Dirs, GioApps};
use alder_domain::{Millis, Timestamp};
use alder_fileops::{Path, Volume, Volumes, volume_of};
use alder_fileops_gio::GioFs;
use alder_proc::{Bytes, CgroupPath, Cgroups, Procs, machine::Machine};
use alder_procfs::{CgroupFs, MachineFs, ProcFs};
use alder_shell_model::quick::Wifi;
use alder_system::System;
use alder_view::Permille;
use libadwaita::{gio, glib, prelude::*};

use crate::link::GroveLink;
use crate::model::{self, Battery, Directory, OverviewView, Sample, Sampler, storage::Drive};

struct Worker {
    host: MachineFs,
    procs: ProcFs,
    groups: CgroupFs,
    refreshed: Option<Instant>,
    sampler: Sampler,
    groves: Directory,
    containers: Option<BTreeSet<CgroupPath>>,
}

/// The mounted drives: first the volume with the user's files, the one Files
/// reports in their home (`/` is not it: on the image that is the small
/// read-only root), then whatever is mounted where drives are added. Other
/// mounts are not listed: they are the system's own. The first value is the home volume's used and total.
fn drives() -> (Option<(Bytes, Bytes)>, Vec<Drive>) {
    let Ok(mounts) = GioFs::new().volumes() else {
        return (None, Vec::new());
    };
    // `/home` is a link into `/var`, so the mount table needs the real path.
    let home = std::env::var_os("HOME")
        .and_then(|home| std::fs::canonicalize(home).ok())
        .and_then(|home| Path::parse(home.to_str()?).ok());
    drives_of(&mounts, home.as_ref())
}

/// Where a person or an administrator mounts another drive. Everything else
/// (`/boot`, `/sysroot`, `/etc`) is the system's own.
fn added(mount: &str) -> bool {
    ["/run/media/", "/media/", "/mnt/", "/var/mnt/"]
        .iter()
        .any(|at| mount.starts_with(at))
}

fn drives_of(mounts: &[Volume], home: Option<&Path>) -> (Option<(Bytes, Bytes)>, Vec<Drive>) {
    let own = home.and_then(|home| volume_of(mounts, home));
    let row = |v: &Volume, this_computer: bool| {
        let total = v.total.bytes();
        let used = total.checked_sub(v.free.bytes())?;
        let names: Vec<_> = v.mount.names().iter().map(|n| n.as_str()).collect();
        (total > 0).then(|| Drive {
            name: if this_computer {
                "This laptop".to_owned()
            } else {
                v.label.as_str().to_owned()
            },
            mount: format!("/{}", names.join("/")),
            removable: !this_computer && v.ejectable,
            used: Bytes::new(used),
            total: Bytes::new(total),
        })
    };
    let first = own.and_then(|v| row(v, true));
    let capacity = first.as_ref().map(|d| (d.used, d.total));
    let others = mounts
        .iter()
        .filter(|v| own.is_none_or(|own| own.id != v.id))
        .filter_map(|v| row(v, false).filter(|d| added(&d.mount)));
    (capacity, first.into_iter().chain(others).collect())
}

/// The network the Wi-Fi is on. Nothing else about a connection has a
/// shared source yet.
fn wifi() -> Option<String> {
    match System::connect()?.wifi() {
        Wifi::On { network } => network,
        Wifi::Absent | Wifi::Off => None,
    }
}

fn battery() -> Option<Battery> {
    let b = System::connect()?.battery()?;
    Some(Battery {
        level: Permille::of(u64::from(b.percent), 100)?,
        // Time to full isn't time remaining on battery.
        left: (!b.charging && b.seconds > 0)
            .then(|| Millis(u64::from(b.seconds).saturating_mul(1000))),
    })
}

impl Worker {
    fn new() -> Self {
        Self {
            host: MachineFs::new("/proc", "/sys"),
            procs: ProcFs::new("/proc"),
            groups: CgroupFs::new("/sys/fs/cgroup", CgroupPath::root()),
            refreshed: None,
            sampler: Sampler::default(),
            groves: Directory::default(),
            containers: None,
        }
    }

    fn read(&mut self) -> Result<Sample, Box<dyn std::error::Error>> {
        if self
            .refreshed
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(60))
        {
            let apps = GioApps::new(Dirs::from_environment());
            let entries = apps.list().unwrap_or_default();
            let startup = apps
                .startup()
                .ok()
                .and_then(|v| u32::try_from(v.len()).ok());
            self.sampler.catalogue(entries, startup);
            self.refreshed = Some(Instant::now());
        }
        let epoch = SystemTime::now().duration_since(UNIX_EPOCH)?;
        let machine = self.host.read()?;
        let processes = self.procs.snapshot()?;
        self.containers = Some(model::link::containers(&processes));
        let (capacity, drives) = drives();
        let details = self.procs.details().unwrap_or_default();
        let folders = self.procs.folders().unwrap_or_default();
        let own = std::process::id();
        let viewer = details
            .iter()
            .find(|(p, _)| p.pid.get() == own)
            .map(|(_, d)| d.owner);
        Ok(Sample {
            viewer,
            now: Timestamp::from_millis(u64::try_from(epoch.as_millis())?),
            machine,
            processes,
            details,
            folders,
            cpusets: self.groups.cpusets().unwrap_or_default(),
            scopes: self.groups.snapshot().ok(),
            groves: self.groves.clone(),
            capacity,
            wifi: wifi(),
            drives,
            battery: battery(),
        })
    }

    fn poll(mut self) -> (Self, Option<OverviewView>) {
        self.containers = None;
        let sample = self
            .read()
            .inspect_err(|error| tracing::debug!(%error, "Monitor sample unavailable"))
            .ok();
        let view = self.sampler.step(sample);
        (self, view)
    }
}

pub fn start(
    window: &libadwaita::ApplicationWindow,
    update: impl Fn(Option<OverviewView>) + 'static,
) {
    let weak = window.downgrade();
    glib::spawn_future_local(async move {
        let mut worker = Worker::new();
        let groves = GroveLink::open();
        while weak.upgrade().is_some_and(|w| w.is_visible()) {
            let start = Instant::now();
            worker.groves = groves.directory();
            let Ok((next, view)) = gio::spawn_blocking(move || worker.poll()).await else {
                tracing::error!("Monitor sampler exited unexpectedly");
                update(None);
                break;
            };
            worker = next;
            if let Some(containers) = worker.containers.take() {
                groves.sampled(containers);
            }
            if weak.upgrade().is_none_or(|w| !w.is_visible()) {
                break;
            }
            update(view);
            glib::timeout_future(Duration::from_secs(1).saturating_sub(start.elapsed())).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use alder_fileops::{Name, Size, VolumeId};

    use super::*;

    #[test]
    fn storage_is_the_volume_holding_home_not_the_images_root() {
        let volume = |id, mount: &str, total, free, ejectable| {
            Some(Volume {
                id: VolumeId::new(id),
                label: Name::new("Stick").ok()?,
                mount: Path::parse(mount).ok()?,
                total: Size::new(total),
                free: Size::new(free),
                ejectable,
            })
        };
        let mounts: Vec<_> = [
            volume(1, "/", 32, 0, false),
            volume(2, "/var", 500, 300, false),
            volume(3, "/run/media/ada/stick", 64, 60, true),
            volume(4, "/sysroot", 500, 300, true),
            volume(5, "/var/mnt/data", 200, 50, false),
        ]
        .into_iter()
        .flatten()
        .collect();
        let home = Path::parse("/var/home/ada").ok();
        let (capacity, drives) = drives_of(&mounts, home.as_ref());
        assert_eq!(capacity, Some((Bytes::new(200), Bytes::new(500))));
        let found: Vec<_> = drives
            .into_iter()
            .map(|d| (d.mount, d.removable, d.used.get(), d.total.get()))
            .collect();
        assert_eq!(
            found,
            [
                ("/var".to_owned(), false, 200, 500),
                ("/run/media/ada/stick".to_owned(), true, 4, 64),
                ("/var/mnt/data".to_owned(), false, 150, 200)
            ]
        );
    }
}
