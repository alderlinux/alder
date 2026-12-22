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
use alder_system::System;
use alder_view::Permille;
use libadwaita::{gio, glib, prelude::*};

use crate::link::GroveLink;
use crate::model::{self, Battery, Directory, OverviewView, Sample, Sampler};

struct Worker {
    host: MachineFs,
    procs: ProcFs,
    groups: CgroupFs,
    refreshed: Option<Instant>,
    sampler: Sampler,
    groves: Directory,
    containers: Option<BTreeSet<CgroupPath>>,
}

/// Used and total bytes of the volume with the user's files, the one Files
/// reports in their home. `/` is not it: on the image that is the small
/// read-only root.
fn capacity() -> Option<(Bytes, Bytes)> {
    let mounts = GioFs::new().volumes().ok()?;
    // `/home` is a link into `/var`, so the mount table needs the real path.
    let home = std::fs::canonicalize(std::env::var_os("HOME")?).ok()?;
    let home = Path::parse(home.to_str()?).ok()?;
    used_of(&mounts, &home)
}

fn used_of(mounts: &[Volume], path: &Path) -> Option<(Bytes, Bytes)> {
    let volume = volume_of(mounts, path)?;
    let total = volume.total.bytes();
    if total == 0 {
        return None;
    }
    Some((
        Bytes::new(total.checked_sub(volume.free.bytes())?),
        Bytes::new(total),
    ))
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
        let details = self.procs.details().unwrap_or_default();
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
            cpusets: self.groups.cpusets().unwrap_or_default(),
            scopes: self.groups.snapshot().ok(),
            groves: self.groves.clone(),
            capacity: capacity(),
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
        let volume = |id, mount: &str, total, free| {
            Some(Volume {
                id: VolumeId::new(id),
                label: Name::new("Volume").ok()?,
                mount: Path::parse(mount).ok()?,
                total: Size::new(total),
                free: Size::new(free),
                ejectable: false,
            })
        };
        let mounts: Vec<_> = [volume(1, "/", 32, 0), volume(2, "/var", 500, 300)]
            .into_iter()
            .flatten()
            .collect();
        let used = Path::parse("/var/home/ada")
            .ok()
            .and_then(|home| used_of(&mounts, &home));
        assert_eq!(used, Some((Bytes::new(200), Bytes::new(500))));
    }
}
