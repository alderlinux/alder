//! `Machine` over `/proc` and `/sys` (or fixture trees).

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use alder_proc::machine::{
    GpuUse, GraphicsClient, GraphicsReading, Machine, MachineReading, Megahertz, MemoryReading,
    Millidegrees, Nanos, ProcessorReading, Sensor, Swap, Temperature, Zram,
};
use alder_proc::{Bytes, Millis, Pid, ProcError, ProcessRef};

use crate::machine_parse as mp;
use crate::parse;

/// Where to look up a PCI device's name, on a real system.
pub const PCI_IDS: &str = "/usr/share/hwdata/pci.ids";

/// Reads the whole machine from `/proc` and `/sys`.
pub struct MachineFs {
    proc: PathBuf,
    sys: PathBuf,
    pci_ids: PathBuf,
    clock: Box<dyn FnMut() -> Millis + Send>,
    /// Paths that failed and were reported; cleared when the path reads again.
    reported: HashSet<PathBuf>,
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
            clock: Box::new(move || {
                Millis::new(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX))
            }),
            reported: HashSet::new(),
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
        self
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
                "amdgpu" => {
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

    fn power(&mut self, hwmons: &[(PathBuf, String)]) -> Option<alder_proc::machine::Milliwatts> {
        for (dir, _) in hwmons {
            if let Some(p) = self.value(&dir.join("power1_average"), mp::power_average) {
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
            let driver = fs::read_link(dev.join("driver"))
                .ok()
                .and_then(|l| l.file_name().and_then(|n| n.to_str()).map(str::to_owned));
            let Some(driver) = driver else { continue };
            if !matches!(driver.as_str(), "amdgpu" | "i915" | "xe") {
                continue;
            }
            return self.graphics_of(&driver, &dev, at, hwmons);
        }
        None
    }

    fn graphics_of(
        &mut self,
        driver: &str,
        dev: &Path,
        at: Millis,
        _hwmons: &[(PathBuf, String)],
    ) -> Option<GraphicsReading> {
        let pdev = fs::read_link(dev)
            .ok()
            .and_then(|l| l.file_name().and_then(|n| n.to_str()).map(str::to_owned));
        let name = {
            let v = self.value(&dev.join("vendor"), mp::hex_id);
            let d = self.value(&dev.join("device"), mp::hex_id);
            match (v, d, fs::read_to_string(&self.pci_ids)) {
                (Some(v), Some(d), Ok(ids)) => mp::pci_name(&ids, v, d),
                _ => None,
            }
        };
        let clients = pdev.map(|p| self.drm_clients(&p)).unwrap_or_default();
        let amd = driver == "amdgpu";
        let engine_total = clients
            .iter()
            .fold(0u64, |a, c| a.saturating_add(c.busy.get()));
        let percent = if amd {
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
        let (memory_used, memory_total, speed) = if amd {
            (
                self.value(&dev.join("mem_info_vram_used"), mp::byte_count),
                self.value(&dev.join("mem_info_vram_total"), mp::byte_count),
                self.value(&dev.join("pp_dpm_sclk"), mp::dpm_current),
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
            memory_shared: !amd,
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
    fn drm_clients(&mut self, pdev: &str) -> Vec<GraphicsClient> {
        let mut out = Vec::new();
        for entry in self.names_in(&self.proc.clone()) {
            let Ok(pid) = entry.parse::<u32>() else {
                continue;
            };
            let dir = self.proc.join(&entry);
            let mut seen = HashSet::new();
            let mut start = None;
            for fd in self.names_in(&dir.join("fd")) {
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
                if client.pdev != pdev || !seen.insert(client.id) {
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
        }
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
        let power = self.power(&hwmons);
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
