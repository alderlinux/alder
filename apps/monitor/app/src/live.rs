//! Window-scoped polling. The GIO pool owns all synchronous reads and
//! model work; at most one observation is in flight per attempt, even after slow I/O.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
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
use alder_view::{Permille, Text};
use libadwaita::{glib, prelude::*};

use crate::link::GroveLink;
use crate::model::{
    self, Battery, BatteryState, Directory, OverviewView, Sample, Sampler,
    loading::{self, Command, DEADLINE, FailureReason, FirstRead, GOAL, Phase},
    power::PowerProfileSnapshot,
    storage::Drive,
};

struct Worker {
    host: MachineFs,
    procs: ProcFs,
    groups: CgroupFs,
    refreshed: Option<Instant>,
    sampler: Sampler,
    groves: Directory,
    containers: Option<BTreeSet<CgroupPath>>,
    owner_names: BTreeMap<alder_proc::machine::Uid, Text>,
}

/// Read UID-to-username mappings from `/etc/passwd` without libc/unsafe.
fn read_owner_names() -> BTreeMap<alder_proc::machine::Uid, Text> {
    let Ok(text) = std::fs::read_to_string("/etc/passwd") else {
        return BTreeMap::new();
    };
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let mut fields = line.split(':');
        let (Some(name), Some(_), Some(uid_str)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if !name.is_empty()
            && let Ok(uid) = uid_str.parse::<u32>()
        {
            map.entry(alder_proc::machine::Uid::new(uid))
                .or_insert_with(|| Text::new(name));
        }
    }
    map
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
    let state = if b.charging {
        BatteryState::Charging
    } else {
        BatteryState::OnBattery
    };
    Some(Battery {
        level: Permille::of(u64::from(b.percent), 100)?,
        state,
        left: (b.seconds > 0).then(|| Millis(u64::from(b.seconds).saturating_mul(1000))),
        health: None,
        charge_limit: None,
    })
}

fn power_profile() -> Option<PowerProfileSnapshot> {
    let sys = System::connect()?;
    let active = sys.profile().map(crate::power::from_profile);
    let offered: Vec<_> = sys
        .profiles_offered()
        .into_iter()
        .map(crate::power::from_profile)
        .collect();
    if active.is_none() && offered.is_empty() {
        return None;
    }
    Some(PowerProfileSnapshot { active, offered })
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
            owner_names: read_owner_names(),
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
            owner_names: self.owner_names.clone(),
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
            power_profile: power_profile(),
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

/// Updates delivered from the live sampler to the window.
pub enum LiveUpdate {
    /// Waiting for the first sample (`14p`).
    Loading,
    /// First reading timed out or failed; Retry is offered.
    Failed(FailureReason),
    /// A valid reading is ready.
    Ready(Box<OverviewView>),
}

struct LiveState {
    first_read: FirstRead,
    origin: Instant,
    active_poller: Option<u64>,
    window: glib::WeakRef<libadwaita::ApplicationWindow>,
    groves: Rc<GroveLink>,
    update: Rc<dyn Fn(LiveUpdate)>,
}

impl LiveState {
    fn now(&self) -> Millis {
        Millis(u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX))
    }

    fn visible(&self) -> bool {
        self.window.upgrade().is_some_and(|w| w.is_visible())
    }
}

/// Handle to the window's live sampler, supporting Retry and clean window-close teardown.
#[derive(Clone)]
pub struct Live {
    state: Rc<RefCell<LiveState>>,
}

impl Live {
    /// Trigger a new first-reading attempt from `ReadingFailed`.
    pub fn retry(&self) {
        let cmd = {
            let mut state = self.state.borrow_mut();
            let now = state.now();
            state.first_read.step(loading::Event::Retry { now })
        };
        if let Command::StartAttempt(attempt) = cmd {
            (self.state.borrow().update)(LiveUpdate::Loading);
            spawn_attempt(self.state.clone(), attempt);
        }
    }

    /// Stop deadline timers and ignore any in-flight worker completion when the window closes.
    pub fn close(&self) {
        self.state
            .borrow_mut()
            .first_read
            .step(loading::Event::WindowClosed);
    }
}

fn spawn_attempt(state: Rc<RefCell<LiveState>>, attempt: u64) {
    let deadline_state = Rc::downgrade(&state);
    glib::timeout_add_local_once(Duration::from_millis(DEADLINE.0), move || {
        let Some(state) = deadline_state.upgrade() else {
            return;
        };
        let failed = {
            let mut inner = state.borrow_mut();
            if !inner.visible() {
                inner.first_read.step(loading::Event::WindowClosed);
                return;
            }
            if !matches!(
                inner.first_read.phase(),
                Phase::Loading { attempt: cur, .. } if cur == attempt
            ) {
                return;
            }
            let now = inner.now();
            inner.first_read.step(loading::Event::Tick { now });
            match inner.first_read.phase() {
                Phase::ReadingFailed { reason, .. } => Some(reason),
                Phase::Loading { .. } | Phase::Ready { .. } | Phase::Closed => None,
            }
        };
        if let Some(reason) = failed {
            (state.borrow().update)(LiveUpdate::Failed(reason));
        }
    });

    alder_ui::tasks::spawn_local(async move {
        let mut worker = Worker::new();
        loop {
            let (visible, closed, groves) = {
                let inner = state.borrow();
                (
                    inner.visible(),
                    inner.first_read.phase() == Phase::Closed,
                    inner.groves.clone(),
                )
            };
            if !visible || closed {
                state
                    .borrow_mut()
                    .first_read
                    .step(loading::Event::WindowClosed);
                break;
            }
            let tick_start = Instant::now();
            worker.groves = groves.directory();
            let Ok((next, view)) = alder_ui::tasks::spawn_blocking(move || worker.poll()).await
            else {
                tracing::error!("Monitor sampler exited unexpectedly");
                let failed = {
                    let mut inner = state.borrow_mut();
                    let now = inner.now();
                    inner.first_read.step(loading::Event::Observed {
                        attempt,
                        now,
                        ok: false,
                    });
                    match inner.first_read.phase() {
                        Phase::ReadingFailed {
                            attempt: cur,
                            reason,
                        } if cur == attempt => Some(reason),
                        _ => None,
                    }
                };
                if let Some(reason) = failed {
                    (state.borrow().update)(LiveUpdate::Failed(reason));
                }
                break;
            };
            worker = next;
            if let Some(containers) = worker.containers.take() {
                groves.sampled(containers);
            }
            let (still_visible, active_poller, missed_goal, failed) = {
                let mut inner = state.borrow_mut();
                if !inner.visible() || inner.first_read.phase() == Phase::Closed {
                    inner.first_read.step(loading::Event::WindowClosed);
                    break;
                }
                let was_ready = matches!(inner.first_read.phase(), Phase::Ready { .. });
                let now = inner.now();
                inner.first_read.step(loading::Event::Observed {
                    attempt,
                    now,
                    ok: view.is_some(),
                });
                let missed = if !was_ready {
                    inner.first_read.missed_goal()
                } else {
                    None
                };
                let failed = if view.is_none() {
                    match inner.first_read.phase() {
                        Phase::ReadingFailed {
                            attempt: cur,
                            reason,
                        } if cur == attempt => Some(reason),
                        _ => None,
                    }
                } else {
                    None
                };
                if view.is_some() && inner.active_poller.is_none() {
                    inner.active_poller = Some(attempt);
                }
                (inner.visible(), inner.active_poller, missed, failed)
            };
            if !still_visible {
                break;
            }
            if let Some(elapsed) = missed_goal {
                tracing::info!(
                    elapsed_ms = elapsed.0,
                    goal_ms = GOAL.0,
                    "Monitor first reading exceeded 1s design goal"
                );
            }
            match view {
                Some(view) => {
                    // Only the winning attempt owns the ongoing 1s loop; a late duplicate
                    // hands off its data once if no active poller owns it, then exits.
                    if active_poller == Some(attempt) {
                        (state.borrow().update)(LiveUpdate::Ready(Box::new(view)));
                    } else {
                        break;
                    }
                }
                None => {
                    if let Some(reason) = failed {
                        (state.borrow().update)(LiveUpdate::Failed(reason));
                        break;
                    }
                    // After already being Ready, a transient failed poll retries on the next tick.
                    if active_poller != Some(attempt) {
                        break;
                    }
                }
            }
            glib::timeout_future(Duration::from_secs(1).saturating_sub(tick_start.elapsed())).await;
        }
    });
}

pub fn start(
    window: &libadwaita::ApplicationWindow,
    groves: Rc<GroveLink>,
    update: impl Fn(LiveUpdate) + 'static,
) -> Live {
    let origin = Instant::now();
    let (first_read, cmd) = FirstRead::start(Millis(0));
    let state = Rc::new(RefCell::new(LiveState {
        first_read,
        origin,
        active_poller: None,
        window: window.downgrade(),
        groves,
        update: Rc::new(update),
    }));
    if let Command::StartAttempt(attempt) = cmd {
        spawn_attempt(state.clone(), attempt);
    }
    Live { state }
}

#[cfg(test)]
mod tests {
    use alder_fileops::{Name, Size, VolumeId};

    use super::*;

    #[test]
    fn stalled_worker_does_not_block_main_loop_and_late_completion_recovers() {
        use std::cell::Cell;
        use std::sync::mpsc;

        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| {
            let (release_tx, release_rx) = mpsc::channel::<()>();
            let first_read = Rc::new(RefCell::new(FirstRead::start(Millis(0)).0));
            let ticks = Rc::new(Cell::new(0u32));
            let observed = Rc::new(Cell::new(false));

            // Spawn a worker blocked on a channel on the GIO blocking pool.
            let fr_done = first_read.clone();
            let obs_done = observed.clone();
            ctx.spawn_local(async move {
                let ok = alder_ui::tasks::spawn_blocking(move || release_rx.recv().is_ok())
                    .await
                    .unwrap_or(false);
                fr_done.borrow_mut().step(loading::Event::Observed {
                    attempt: 1,
                    now: Millis(6_200),
                    ok,
                });
                obs_done.set(true);
            });

            // Schedule a main-loop task on this context to prove the main loop stays
            // responsive while the worker thread is blocked.
            let ticks_cb = ticks.clone();
            ctx.spawn_local(async move {
                ticks_cb.set(ticks_cb.get() + 1);
            });

            while ticks.get() == 0 {
                ctx.iteration(true);
            }
            assert_eq!(ticks.get(), 1);
            assert!(!observed.get());

            // Advance controlled time past the 5 s deadline while worker is still stalled.
            first_read
                .borrow_mut()
                .step(loading::Event::Tick { now: DEADLINE });
            assert_eq!(
                first_read.borrow().phase(),
                Phase::ReadingFailed {
                    attempt: 1,
                    reason: FailureReason::TimedOut,
                }
            );

            // Release the stalled worker; late completion recovers to Ready.
            release_tx.send(()).unwrap();
            while !observed.get() {
                ctx.iteration(true);
            }
            assert_eq!(
                first_read.borrow().phase(),
                Phase::Ready {
                    first_sample: Millis(6_200),
                }
            );
        })
        .unwrap();
    }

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
