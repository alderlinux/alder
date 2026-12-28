//! `Machine` over `/proc` and `/sys` (or fixture trees).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

use alder_proc::machine::{
    GpuUse, GraphicsClient, GraphicsReading, Machine, MachineReading, Megahertz, MemoryReading,
    Millidegrees, Milliwatts, Nanos, ProcessorReading, Sensor, Swap, Temperature, Zram,
};
use alder_proc::{Bytes, Millis, Pid, ProcError, ProcessRef, StartTime};

use crate::machine_parse as mp;
use crate::parse;

/// Where to look up a PCI device's name, on a real system.
pub const PCI_IDS: &str = "/usr/share/hwdata/pci.ids";

/// How often to do a full `/proc/<pid>/fd/*` scan to discover new DRM clients, in milliseconds.
/// Between full scans, only previously discovered DRM file descriptors are re-read.
const DRM_RESCAN_INTERVAL_MS: u64 = 5_000;

/// Process-wide cache of the system `pci.ids` file so the ~1.5 MB table is read at most once.
static DEFAULT_PCI_IDS: OnceLock<Option<String>> = OnceLock::new();

#[derive(Clone, Debug)]
struct CachedDrmProcess {
    pid: u32,
    start: StartTime,
    fds: Vec<String>,
}

/// Reads the whole machine from `/proc` and `/sys`.
pub struct MachineFs {
    proc: PathBuf,
    sys: PathBuf,
    pci_ids: PathBuf,
    custom_pci_ids: OnceLock<Option<String>>,
    pci_names: HashMap<(u16, u16), Option<String>>,
    clock: Box<dyn FnMut() -> Millis + Send>,
    /// Paths that failed and were reported; cleared when the path reads again.
    reported: HashSet<PathBuf>,
    /// Last RAPL package energy sample (`(timestamp, domain_dir_name -> energy_uj)`).
    rapl_prev: Option<(Millis, BTreeMap<String, u64>)>,
    /// Cached DRM client file descriptors and when they were last discovered.
    drm_scan_at: Option<Millis>,
    drm_scan_pdev: Option<String>,
    drm_clients_cache: Vec<CachedDrmProcess>,
}

impl std::fmt::Debug for MachineFs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MachineFs")
            .field("proc", &self.proc)
            .field("sys", &self.sys)
            .finish()
    }
}

impl MachineFs {
    /// `proc` is `/proc` and `sys` is `/sys` on a real system.
    pub fn new(proc: impl Into<PathBuf>, sys: impl Into<PathBuf>) -> Self {
        let started = Instant::now();
        Self {
            proc: proc.into(),
            sys: sys.into(),
            pci_ids: PathBuf::from(PCI_IDS),
            custom_pci_ids: OnceLock::new(),
            pci_names: HashMap::new(),
            clock: Box::new(move || {
                Millis::new(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX))
            }),
            reported: HashSet::new(),
            rapl_prev: None,
            drm_scan_at: None,
            drm_scan_pdev: None,
            drm_clients_cache: Vec::new(),
        }
    }

    /// Stamps readings from this clock instead of the real one (a test's logical clock).
    pub fn with_clock(mut self, clock: impl FnMut() -> Millis + Send + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }

    /// Looks device names up in this `pci.ids`.
    pub fn with_pci_ids(mut self, path: impl Into<PathBuf>) -> Self {
        self.pci_ids = path.into();
        self.custom_pci_ids = OnceLock::new();
        self.pci_names.clear();
        self
    }

    fn pci_device_name(&mut self, vendor: u16, device: u16) -> Option<String> {
        if let Some(cached) = self.pci_names.get(&(vendor, device)) {
            return cached.clone();
        }
        let ids = if self.pci_ids == Path::new(PCI_IDS) {
            DEFAULT_PCI_IDS
                .get_or_init(|| fs::read_to_string(PCI_IDS).ok())
                .as_deref()
        } else {
            let path = &self.pci_ids;
            self.custom_pci_ids
                .get_or_init(|| fs::read_to_string(path).ok())
                .as_deref()
        };
        let found = ids.and_then(|text| mp::pci_name(text, vendor, device));
        self.pci_names.insert((vendor, device), found.clone());
        found
    }

    fn warn_once(&mut self, path: &Path, what: &str) {
        if self.reported.insert(path.to_owned()) {
            tracing::warn!(path = %path.display(), "{what}");
        }
    }

    /// An optional file: not there is silently absent; unreadable is absent and reported once.
    fn text(&mut self, path: &Path) -> Option<String> {
        match fs::read_to_string(path) {
            Ok(t) => Some(t),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => {
                self.warn_once(path, &format!("cannot read: {e}"));
                None
            }
        }
    }

    /// An optional file read and parsed; a file that does not parse is absent and reported once.
    fn value<T>(&mut self, path: &Path, parse: impl Fn(&str) -> Option<T>) -> Option<T> {
        let text = self.text(path)?;
        let got = parse(&text);
        if got.is_none() {
            self.warn_once(path, "not in the expected format");
        } else {
            self.reported.remove(path);
        }
        got
    }

    /// A file every Linux has: a failure is the whole reading failing.
    fn required(&mut self, path: &Path) -> Result<String, ProcError> {
        match fs::read_to_string(path) {
            Ok(t) => Ok(t),
            Err(e) => {
                self.warn_once(path, &format!("cannot read: {e}"));
                Err(ProcError::Unavailable)
            }
        }
    }

    fn names_in(&self, dir: &Path) -> Vec<String> {
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        names.sort();
        names
    }

    fn processor(&mut self) -> Result<ProcessorReading, ProcError> {
        let text = self.required(&self.proc.join("stat"))?;
        let (total, cores) = mp::proc_stat(&text).map_err(|_e| {
            self.warn_once(&self.proc.join("stat"), "not in the expected format");
            ProcError::Malformed
        })?;
        let cpu_dir = self.sys.join("devices/system/cpu");
        let (mut sum, mut count, mut max) = (0u64, 0u64, None::<Megahertz>);
        for name in self.names_in(&cpu_dir) {
            let is_cpu = name
                .strip_prefix("cpu")
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
            if !is_cpu {
                continue;
            }
            let freq = cpu_dir.join(&name).join("cpufreq");
            if let Some(cur) = self.value(&freq.join("scaling_cur_freq"), mp::freq_khz) {
                sum = sum.saturating_add(u64::from(cur.get()));
                count = count.saturating_add(1);
            }
            if let Some(m) = self.value(&freq.join("cpuinfo_max_freq"), mp::freq_khz) {
                max = Some(max.map_or(m, |x| x.max(m)));
            }
        }
        let speed = sum
            .checked_div(count)
            .and_then(|v| u32::try_from(v).ok())
            .map(Megahertz::new);
        self.reported.remove(&self.proc.join("stat"));
        let uptime = self.value(&self.proc.join("uptime"), mp::uptime);
        Ok(ProcessorReading {
            total,
            cores,
            speed,
            max_speed: max,
            uptime,
        })
    }

    fn memory(&mut self) -> Result<MemoryReading, ProcError> {
        let text = self.required(&self.proc.join("meminfo"))?;
        let m = mp::meminfo(&text).map_err(|_e| {
            self.warn_once(&self.proc.join("meminfo"), "not in the expected format");
            ProcError::Malformed
        })?;
        self.reported.remove(&self.proc.join("meminfo"));
        let swap = match (m.swap_total, m.swap_free) {
            (Some(total), Some(free)) => Some(Swap { total, free }),
            _ => None,
        };
        let mut zram: Option<Zram> = None;
        for name in self.names_in(&self.sys.join("block")) {
            if !name.starts_with("zram") {
                continue;
            }
            if let Some(z) = self.value(
                &self.sys.join("block").join(&name).join("mm_stat"),
                mp::zram_mm_stat,
            ) {
                zram = Some(match zram {
                    Some(a) => Zram {
                        stored: a.stored.checked_add(z.stored).unwrap_or(a.stored),
                        compressed: a
                            .compressed
                            .checked_add(z.compressed)
                            .unwrap_or(a.compressed),
                    },
                    None => z,
                });
            }
        }
        let pressure = self.value(&self.proc.join("pressure/memory"), mp::pressure);
        Ok(MemoryReading {
            total: m.total,
            available: m.available,
            cache: m.cache,
            swap,
            zram,
            pressure,
        })
    }

    fn whole_disks(&self) -> BTreeSet<String> {
        self.names_in(&self.sys.join("block"))
            .into_iter()
            .filter(|n| {
                !["loop", "ram", "zram", "dm-", "md", "sr", "fd", "nbd"]
                    .iter()
                    .any(|p| n.starts_with(p))
            })
            .collect()
    }

    /// Each hwmon directory with its `name`.
    fn hwmons(&mut self) -> Vec<(PathBuf, String)> {
        let base = self.sys.join("class/hwmon");
        let mut out = Vec::new();
        for n in self.names_in(&base) {
            let dir = base.join(&n);
            if let Some(name) = self.text(&dir.join("name")) {
                out.push((dir, name.trim().to_owned()));
            }
        }
        out
    }

    fn temp(&mut self, path: &Path) -> Option<Millidegrees> {
        self.value(path, mp::temp_input)
    }

    fn temperatures(&mut self, hwmons: &[(PathBuf, String)]) -> Vec<Temperature> {
        let mut out = Vec::new();
        // Processor: the first of these that gives a reading.
        let mut cpu = None;
        for wanted in ["k10temp", "coretemp", "zenpower"] {
            for (dir, _) in hwmons.iter().filter(|(_, n)| n == wanted) {
                let input = if wanted == "coretemp" {
                    self.package_input(dir)
                } else {
                    Some(dir.join("temp1_input"))
                };
                if let Some(t) = input.and_then(|p| self.temp(&p)) {
                    cpu = Some(t);
                    break;
                }
            }
            if cpu.is_some() {
                break;
            }
        }
        if cpu.is_none() {
            for wanted in ["x86_pkg_temp", "acpitz"] {
                let base = self.sys.join("class/thermal");
                for z in self.names_in(&base) {
                    if !z.starts_with("thermal_zone") {
                        continue;
                    }
                    let dir = base.join(&z);
                    let kind = self.text(&dir.join("type")).unwrap_or_default();
                    if kind.trim() == wanted {
                        cpu = self.temp(&dir.join("temp"));
                        if cpu.is_some() {
                            break;
                        }
                    }
                }
                if cpu.is_some() {
                    break;
                }
            }
        }
        if let Some(value) = cpu {
            out.push(Temperature {
                sensor: Sensor::Processor,
                value,
            });
        }
        for (dir, name) in hwmons {
            match name.as_str() {
                "nvme" | "drivetemp" => {
                    if let Some(value) = self.temp(&dir.join("temp1_input")) {
                        out.push(Temperature {
                            sensor: Sensor::Drive(self.drive_name(dir)),
                            value,
                        });
                    }
                }
                "amdgpu" | "nvidia" => {
                    if let Some(value) = self.temp(&dir.join("temp1_input")) {
                        out.push(Temperature {
                            sensor: Sensor::Graphics,
                            value,
                        });
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// The `tempN_input` whose label is the package.
    fn package_input(&mut self, dir: &Path) -> Option<PathBuf> {
        for n in self.names_in(dir) {
            let Some(index) = n
                .strip_prefix("temp")
                .and_then(|r| r.strip_suffix("_label"))
            else {
                continue;
            };
            let label = self.text(&dir.join(&n)).unwrap_or_default();
            if label.trim().starts_with("Package") {
                return Some(dir.join(format!("temp{index}_input")));
            }
        }
        None
    }

    /// A drive's device name: the block device below `device/block` (`sda`), else the name of the
    /// device the hwmon hangs off (`nvme0`).
    fn drive_name(&self, hwmon: &Path) -> String {
        let device = hwmon.join("device");
        if let Some(b) = self.names_in(&device.join("block")).into_iter().next() {
            return b;
        }
        fs::read_link(&device)
            .ok()
            .and_then(|l| l.file_name().and_then(|n| n.to_str()).map(str::to_owned))
            .unwrap_or_else(|| "drive".to_owned())
    }

    /// Reads top-level Intel/AMD RAPL package domains from `/sys/class/powercap` and computes
    /// average power in milliwatts from the delta since the previous tick. Returns `None` on the
    /// first tick (while recording the baseline) or when RAPL counters are absent/unreadable.
    fn rapl_power(&mut self, at: Millis) -> Option<Milliwatts> {
        let base = self.sys.join("class/powercap");
        let mut all_domains: Vec<(String, Option<String>, u64, Option<u64>)> = Vec::new();
        for dir_name in self.names_in(&base) {
            if !mp::is_rapl_package_dir(&dir_name) {
                continue;
            }
            let dir = base.join(&dir_name);
            let Some(energy) = self.value(&dir.join("energy_uj"), mp::energy_uj) else {
                continue;
            };
            let label = self.text(&dir.join("name")).map(|s| s.trim().to_owned());
            let max_range = self.value(&dir.join("max_energy_range_uj"), mp::energy_uj);
            all_domains.push((dir_name, label, energy, max_range));
        }
        if all_domains.is_empty() {
            return None;
        }
        // If a whole-platform `psys` domain is present, prefer it alone so we do not double-count
        // package domains inside `psys`.
        let selected: Vec<(String, u64, Option<u64>)> =
            if let Some((dir_name, _, energy, max_range)) = all_domains
                .iter()
                .find(|(_, label, _, _)| label.as_deref() == Some("psys"))
            {
                vec![(dir_name.clone(), *energy, *max_range)]
            } else {
                all_domains
                    .into_iter()
                    .map(|(dir_name, _, energy, max_range)| (dir_name, energy, max_range))
                    .collect()
            };

        let cur_map: BTreeMap<String, u64> = selected
            .iter()
            .map(|(name, energy, _)| (name.clone(), *energy))
            .collect();

        let reading = if let Some((prev_at, prev_map)) = &self.rapl_prev
            && at > *prev_at
        {
            let dt_ms = at.get().saturating_sub(prev_at.get());
            let mut total_duj = 0u64;
            let mut matched = false;
            for (name, energy, max_range) in &selected {
                if let Some(&prev_energy) = prev_map.get(name)
                    && let Some(delta) = mp::rapl_delta_uj(prev_energy, *energy, *max_range)
                {
                    total_duj = total_duj.saturating_add(delta);
                    matched = true;
                }
            }
            // 1 microjoule / 1 millisecond == 1 milliwatt.
            matched.then(|| Milliwatts::new(total_duj / dt_ms))
        } else {
            None
        };

        self.rapl_prev = Some((at, cur_map));
        reading
    }

    fn power(&mut self, at: Millis, hwmons: &[(PathBuf, String)]) -> Option<Milliwatts> {
        if let Some(p) = self.rapl_power(at) {
            return Some(p);
        }
        for (dir, _) in hwmons {
            if let Some(p) = self.value(&dir.join("power1_average"), mp::power_average) {
                return Some(p);
            }
        }
        for (dir, _) in hwmons {
            if let Some(p) = self.value(&dir.join("power1_input"), mp::power_average) {
                return Some(p);
            }
        }
        None
    }

    fn graphics(&mut self, at: Millis, hwmons: &[(PathBuf, String)]) -> Option<GraphicsReading> {
        let drm = self.sys.join("class/drm");
        for card in self.names_in(&drm) {
            let is_card = card
                .strip_prefix("card")
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
            if !is_card {
                continue;
            }
            let dev = drm.join(&card).join("device");
            let uevent = self.text(&dev.join("uevent"));
            let driver = fs::read_link(dev.join("driver"))
                .ok()
                .and_then(|l| l.file_name().and_then(|n| n.to_str()).map(str::to_owned))
                .or_else(|| uevent.as_deref().and_then(mp::uevent_driver));
            let Some(driver) = driver else { continue };
            if !matches!(driver.as_str(), "amdgpu" | "i915" | "xe" | "nvidia") {
                continue;
            }
            return self.graphics_of(&driver, &dev, uevent.as_deref(), at, hwmons);
        }
        None
    }

    fn nvidia_model(&mut self, pdev: Option<&str>) -> Option<String> {
        let gpus_dir = self.proc.join("driver/nvidia/gpus");
        if let Some(p) = pdev
            && let Some(model) =
                self.value(&gpus_dir.join(p).join("information"), mp::nvidia_gpu_model)
        {
            return Some(model);
        }
        for entry in self.names_in(&gpus_dir) {
            if let Some(model) = self.value(
                &gpus_dir.join(&entry).join("information"),
                mp::nvidia_gpu_model,
            ) {
                return Some(model);
            }
        }
        None
    }

    fn graphics_of(
        &mut self,
        driver: &str,
        dev: &Path,
        uevent: Option<&str>,
        at: Millis,
        _hwmons: &[(PathBuf, String)],
    ) -> Option<GraphicsReading> {
        let pdev = fs::read_link(dev)
            .ok()
            .and_then(|l| l.file_name().and_then(|n| n.to_str()).map(str::to_owned))
            .or_else(|| uevent.and_then(mp::uevent_pci_slot));
        let pci_ids_name = {
            let v = self.value(&dev.join("vendor"), mp::hex_id);
            let d = self.value(&dev.join("device"), mp::hex_id);
            let pair = match (v, d) {
                (Some(v), Some(d)) => Some((v, d)),
                _ => uevent.and_then(mp::uevent_pci_id),
            };
            pair.and_then(|(v, d)| self.pci_device_name(v, d))
        };
        let nvidia = driver == "nvidia";
        let name = if nvidia {
            self.nvidia_model(pdev.as_deref()).or(pci_ids_name)
        } else {
            pci_ids_name
        };
        let clients = pdev
            .as_deref()
            .map(|p| self.drm_clients(p, at))
            .unwrap_or_default();
        let amd = driver == "amdgpu";
        let discrete = amd || nvidia;
        let engine_total = clients
            .iter()
            .fold(0u64, |a, c| a.saturating_add(c.busy.get()));
        let percent = if discrete {
            self.value(&dev.join("gpu_busy_percent"), mp::percent)
        } else {
            None
        };
        let usage = match percent {
            Some(p) => GpuUse::Percent(p),
            None => GpuUse::EngineTime {
                busy: Nanos::new(engine_total),
                elapsed: Nanos::new(at.get().saturating_mul(1_000_000)),
            },
        };
        let (memory_used, memory_total, speed) = if discrete {
            (
                self.value(&dev.join("mem_info_vram_used"), mp::byte_count),
                self.value(&dev.join("mem_info_vram_total"), mp::byte_count),
                if amd {
                    self.value(&dev.join("pp_dpm_sclk"), mp::dpm_current)
                } else {
                    None
                },
            )
        } else {
            let used = clients
                .iter()
                .try_fold(None::<Bytes>, |acc, c| match (acc, c.memory) {
                    (a, None) => Some(a),
                    (None, Some(m)) => Some(Some(m)),
                    (Some(a), Some(m)) => a.checked_add(m).map(Some),
                })
                .flatten();
            let freq = self
                .value(
                    &dev.join("drm")
                        .join(format!("{}/gt_cur_freq_mhz", self.card_of(dev))),
                    |t| t.trim().parse::<u32>().ok().map(Megahertz::new),
                )
                .or_else(|| {
                    self.value(&dev.join("gt/gt0/rps_cur_freq_mhz"), |t| {
                        t.trim().parse::<u32>().ok().map(Megahertz::new)
                    })
                });
            (used, None, freq)
        };
        Some(GraphicsReading {
            driver: driver.to_owned(),
            device: name,
            usage,
            memory_used,
            memory_total,
            memory_shared: !discrete,
            speed,
            clients,
        })
    }

    fn card_of(&self, dev: &Path) -> String {
        self.names_in(&dev.join("drm"))
            .into_iter()
            .find(|n| n.starts_with("card"))
            .unwrap_or_default()
    }

    /// Every process holding a DRM file of the device `pdev`, each client once.
    /// Full `/proc/<pid>/fd/*` discovery runs at most once per [`DRM_RESCAN_INTERVAL_MS`];
    /// intermediate ticks re-read only the already-discovered DRM file descriptors.
    fn drm_clients(&mut self, pdev: &str, at: Millis) -> Vec<GraphicsClient> {
        let needs_full_scan = match (self.drm_scan_at, self.drm_scan_pdev.as_deref()) {
            (Some(last), Some(last_pdev)) if last_pdev == pdev && at >= last => {
                at.get().saturating_sub(last.get()) >= DRM_RESCAN_INTERVAL_MS
            }
            _ => true,
        };
        if needs_full_scan {
            return self.drm_clients_full_scan(pdev, at);
        }
        self.drm_clients_from_cache(pdev)
    }

    fn drm_clients_full_scan(&mut self, pdev: &str, at: Millis) -> Vec<GraphicsClient> {
        let mut out = Vec::new();
        let mut cached = Vec::new();
        let Ok(proc_entries) = fs::read_dir(&self.proc) else {
            self.drm_scan_at = Some(at);
            self.drm_scan_pdev = Some(pdev.to_owned());
            self.drm_clients_cache.clear();
            return out;
        };
        for entry in proc_entries.filter_map(Result::ok) {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let Ok(pid) = name.parse::<u32>() else {
                continue;
            };
            let dir = self.proc.join(&name);
            let Ok(fd_entries) = fs::read_dir(dir.join("fd")) else {
                continue;
            };
            let mut seen = HashSet::new();
            let mut start = None;
            let mut matching_fds = Vec::new();
            for fd_entry in fd_entries.filter_map(Result::ok) {
                let Ok(fd) = fd_entry.file_name().into_string() else {
                    continue;
                };
                let Ok(target) = fs::read_link(dir.join("fd").join(&fd)) else {
                    continue;
                };
                if !target.starts_with("/dev/dri/") {
                    continue;
                }
                // Another user's fdinfo is unreadable; such a client is not listed.
                let Ok(text) = fs::read_to_string(dir.join("fdinfo").join(&fd)) else {
                    continue;
                };
                let Some(client) = mp::drm_fdinfo(&text) else {
                    continue;
                };
                if client.pdev != pdev {
                    continue;
                }
                matching_fds.push(fd);
                if !seen.insert(client.id) {
                    continue;
                }
                if start.is_none() {
                    start = fs::read_to_string(dir.join("stat"))
                        .ok()
                        .and_then(|t| parse::stat(&t).ok())
                        .map(|s| s.start);
                }
                let Some(start) = start else { continue };
                out.push(GraphicsClient {
                    process: ProcessRef::new(Pid::new(pid), start),
                    busy: Nanos::new(client.engine_ns),
                    memory: client.memory,
                });
            }
            if let Some(start) = start
                && !matching_fds.is_empty()
            {
                cached.push(CachedDrmProcess {
                    pid,
                    start,
                    fds: matching_fds,
                });
            }
        }
        out.sort_by_key(|c| c.process);
        self.drm_scan_at = Some(at);
        self.drm_scan_pdev = Some(pdev.to_owned());
        self.drm_clients_cache = cached;
        out
    }

    fn drm_clients_from_cache(&mut self, pdev: &str) -> Vec<GraphicsClient> {
        let mut out = Vec::new();
        let mut still_live = Vec::with_capacity(self.drm_clients_cache.len());
        for proc_entry in &self.drm_clients_cache {
            let dir = self.proc.join(proc_entry.pid.to_string());
            let Some(live_start) = fs::read_to_string(dir.join("stat"))
                .ok()
                .and_then(|t| parse::stat(&t).ok())
                .map(|s| s.start)
            else {
                continue;
            };
            if live_start != proc_entry.start {
                continue;
            }
            let mut seen = HashSet::new();
            let mut live_fds = Vec::new();
            for fd in &proc_entry.fds {
                let Ok(target) = fs::read_link(dir.join("fd").join(fd)) else {
                    continue;
                };
                if !target.starts_with("/dev/dri/") {
                    continue;
                }
                let Ok(text) = fs::read_to_string(dir.join("fdinfo").join(fd)) else {
                    continue;
                };
                let Some(client) = mp::drm_fdinfo(&text) else {
                    continue;
                };
                if client.pdev != pdev {
                    continue;
                }
                live_fds.push(fd.clone());
                if !seen.insert(client.id) {
                    continue;
                }
                out.push(GraphicsClient {
                    process: ProcessRef::new(Pid::new(proc_entry.pid), live_start),
                    busy: Nanos::new(client.engine_ns),
                    memory: client.memory,
                });
            }
            if !live_fds.is_empty() {
                still_live.push(CachedDrmProcess {
                    pid: proc_entry.pid,
                    start: live_start,
                    fds: live_fds,
                });
            }
        }
        out.sort_by_key(|c| c.process);
        self.drm_clients_cache = still_live;
        out
    }
}

impl Machine for MachineFs {
    fn read(&mut self) -> Result<MachineReading, ProcError> {
        let at = (self.clock)();
        let processor = self.processor()?;
        let memory = self.memory()?;
        let whole = self.whole_disks();
        let storage = self
            .text(&self.proc.join("diskstats"))
            .and_then(|t| mp::diskstats(&t, |n| whole.contains(n)));
        let network = self
            .text(&self.proc.join("net/dev"))
            .map(|t| mp::net_dev(&t))
            .unwrap_or_default();
        let hwmons = self.hwmons();
        let temperatures = self.temperatures(&hwmons);
        let power = self.power(at, &hwmons);
        let graphics = self.graphics(at, &hwmons);
        Ok(MachineReading {
            at,
            processor,
            memory,
            storage,
            network,
            temperatures,
            graphics,
            power,
        })
    }
}
