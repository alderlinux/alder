//! Parsers for the whole-machine sources: `/proc/stat`, `/proc/meminfo`, `/proc/pressure/memory`,
//! `/proc/uptime`, `/proc/diskstats`, `/proc/net/dev`, the sysfs one-value files, zram's
//! `mm_stat`, DRM's `fdinfo` and `pci.ids`. Pure: text in, a typed result out. None of them
//! panics on any input (each is property-tested against arbitrary text), and none turns a
//! missing or unreadable figure into zero: it returns `None` or an error.

use alder_proc::machine::{
    CoreSet, CoreTime, Megahertz, Millidegrees, Milliwatts, NetInterface, Percent, Pressure,
    StorageReading, Ticks, Uid, Zram,
};
use alder_proc::{Bytes, CpuLoad, Millis};

use crate::parse::ParseError;

fn num(text: &str, what: &'static str) -> Result<u64, ParseError> {
    text.parse::<u64>()
        .map_err(|_error| ParseError::NotANumber(what))
}

/// One `cpu` line: busy is everything but idle and waiting for input or output; guest time is
/// already inside user time and is not added again.
fn cpu_line(rest: &str) -> Result<CoreTime, ParseError> {
    let mut fields = Vec::new();
    for f in rest.split_whitespace().take(8) {
        fields.push(num(f, "cpu time")?);
    }
    // user nice system idle iowait irq softirq steal; older kernels stop earlier, but the first
    // four are always there.
    if fields.len() < 4 {
        return Err(ParseError::Missing("cpu times"));
    }
    let mut total = 0u64;
    for f in &fields {
        total = total.checked_add(*f).ok_or(ParseError::Overflow("cpu"))?;
    }
    let idle = fields
        .get(3)
        .copied()
        .unwrap_or(0)
        .saturating_add(fields.get(4).copied().unwrap_or(0));
    Ok(CoreTime {
        busy: Ticks::new(total.saturating_sub(idle)),
        total: Ticks::new(total),
    })
}

/// `/proc/stat`: the whole machine's time and each core's, in index order.
pub fn proc_stat(text: &str) -> Result<(CoreTime, Vec<CoreTime>), ParseError> {
    let mut total = None;
    let mut cores: Vec<(u64, CoreTime)> = Vec::new();
    for line in text.lines() {
        let Some((name, rest)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        if name == "cpu" {
            total = Some(cpu_line(rest)?);
        } else if let Some(index) = name.strip_prefix("cpu")
            && let Ok(i) = index.parse::<u64>()
        {
            cores.push((i, cpu_line(rest)?));
        }
    }
    cores.sort_by_key(|(i, _)| *i);
    Ok((
        total.ok_or(ParseError::Missing("cpu line"))?,
        cores.into_iter().map(|(_, c)| c).collect(),
    ))
}

/// What `/proc/meminfo` gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemInfo {
    pub total: Bytes,
    pub available: Bytes,
    /// `Cached` plus `SReclaimable`.
    pub cache: Bytes,
    pub swap_total: Option<Bytes>,
    pub swap_free: Option<Bytes>,
}

fn kib(value: &str) -> Option<Bytes> {
    let mut parts = value.split_whitespace();
    let n = parts.next()?.parse::<u64>().ok()?;
    match parts.next() {
        Some("kB") | None => n.checked_mul(1024).map(Bytes::new),
        Some(_) => None,
    }
}

pub fn meminfo(text: &str) -> Result<MemInfo, ParseError> {
    let (mut total, mut available, mut cached, mut reclaimable) = (None, None, None, None);
    let (mut swap_total, mut swap_free) = (None, None);
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let slot = match key {
            "MemTotal" => &mut total,
            "MemAvailable" => &mut available,
            "Cached" => &mut cached,
            "SReclaimable" => &mut reclaimable,
            "SwapTotal" => &mut swap_total,
            "SwapFree" => &mut swap_free,
            _ => continue,
        };
        *slot = kib(value);
    }
    let cache = cached
        .ok_or(ParseError::Missing("Cached"))?
        .checked_add(reclaimable.unwrap_or(Bytes::new(0)))
        .ok_or(ParseError::Overflow("cache"))?;
    Ok(MemInfo {
        total: total.ok_or(ParseError::Missing("MemTotal"))?,
        available: available.ok_or(ParseError::Missing("MemAvailable"))?,
        cache,
        swap_total,
        swap_free,
    })
}

/// A decimal like `12.34` as hundredths (`1234`); more digits are cut, not rounded.
fn hundredths(text: &str) -> Option<u64> {
    let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
    let whole = whole.parse::<u64>().ok()?;
    let mut digits = frac.chars().take(2);
    let mut f = 0u64;
    for _ in 0..2 {
        let d = match digits.next() {
            Some(c) => u64::from(c.to_digit(10)?),
            None => 0,
        };
        f = f * 10 + d;
    }
    whole.checked_mul(100)?.checked_add(f)
}

/// `/proc/pressure/memory`: the `some avg10` share. `Some(Pressure::None)` is a file that was
/// read and reports none; `None` is a file that does not say.
pub fn pressure(text: &str) -> Option<Pressure> {
    let line = text.lines().find(|l| l.starts_with("some "))?;
    let value = line
        .split_whitespace()
        .find_map(|f| f.strip_prefix("avg10="))?;
    match hundredths(value)? {
        0 => Some(Pressure::None),
        n => Some(Pressure::Some(CpuLoad::new(n))),
    }
}

/// `/proc/uptime`: seconds since boot, to the millisecond.
pub fn uptime(text: &str) -> Option<Millis> {
    let first = text.split_whitespace().next()?;
    let (whole, frac) = first.split_once('.').unwrap_or((first, ""));
    let whole = whole.parse::<u64>().ok()?;
    let mut f = 0u64;
    let mut digits = frac.chars();
    for _ in 0..3 {
        let d = match digits.next() {
            Some(c) => u64::from(c.to_digit(10)?),
            None => 0,
        };
        f = f * 10 + d;
    }
    whole.checked_mul(1000)?.checked_add(f).map(Millis::new)
}

/// `/proc/diskstats`: bytes read and written (512-byte sectors), summed over the devices for
/// which `whole_disk` says true. The caller decides which names are whole disks, so partitions,
/// loop devices and device-mapper layers are not counted twice. `None` if no device matched.
pub fn diskstats(text: &str, whole_disk: impl Fn(&str) -> bool) -> Option<StorageReading> {
    let (mut read, mut written, mut any) = (0u64, 0u64, false);
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let (Some(name), Some(r), Some(w)) = (f.get(2), f.get(5), f.get(9)) else {
            continue;
        };
        if !whole_disk(name) {
            continue;
        }
        let (Ok(r), Ok(w)) = (r.parse::<u64>(), w.parse::<u64>()) else {
            continue;
        };
        read = read.checked_add(r.checked_mul(512)?)?;
        written = written.checked_add(w.checked_mul(512)?)?;
        any = true;
    }
    any.then(|| StorageReading {
        read: Bytes::new(read),
        written: Bytes::new(written),
    })
}

/// `/proc/net/dev`: every interface but loopback.
pub fn net_dev(text: &str) -> Vec<NetInterface> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some((name, rest)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() || name == "lo" || name.contains(char::is_whitespace) {
            continue;
        }
        let f: Vec<&str> = rest.split_whitespace().collect();
        let (Some(rx), Some(tx)) = (f.first(), f.get(8)) else {
            continue;
        };
        if let (Ok(rx), Ok(tx)) = (rx.parse::<u64>(), tx.parse::<u64>()) {
            out.push(NetInterface {
                name: name.to_owned(),
                received: Bytes::new(rx),
                sent: Bytes::new(tx),
            });
        }
    }
    out
}

/// `/sys/block/zram*/mm_stat`: `orig_data_size compr_data_size ...`.
pub fn zram_mm_stat(text: &str) -> Option<Zram> {
    let mut f = text.split_whitespace();
    let stored = f.next()?.parse::<u64>().ok()?;
    let compressed = f.next()?.parse::<u64>().ok()?;
    Some(Zram {
        stored: Bytes::new(stored),
        compressed: Bytes::new(compressed),
    })
}

fn single_signed(text: &str) -> Option<i64> {
    text.trim().parse::<i64>().ok()
}

/// `scaling_cur_freq` and `cpuinfo_max_freq`: kilohertz.
pub fn freq_khz(text: &str) -> Option<Megahertz> {
    let khz = text.trim().parse::<u64>().ok()?;
    u32::try_from(khz / 1000).ok().map(Megahertz::new)
}

/// A hwmon `temp*_input`: millidegrees Celsius; outside -40 to 150 degrees is no reading.
pub fn temp_input(text: &str) -> Option<Millidegrees> {
    i32::try_from(single_signed(text)?)
        .ok()
        .and_then(Millidegrees::new)
}

/// A hwmon `power*_average`: microwatts.
pub fn power_average(text: &str) -> Option<Milliwatts> {
    let uw = text.trim().parse::<u64>().ok()?;
    Some(Milliwatts::new(uw / 1000))
}

/// `gpu_busy_percent`.
pub fn percent(text: &str) -> Option<Percent> {
    Percent::new(text.trim().parse::<u8>().ok()?)
}

/// A file holding one number of bytes (`mem_info_vram_used`).
pub fn byte_count(text: &str) -> Option<Bytes> {
    text.trim().parse::<u64>().ok().map(Bytes::new)
}

/// amdgpu's `pp_dpm_sclk`: the line marked with `*`, like `1: 1500Mhz *`.
pub fn dpm_current(text: &str) -> Option<Megahertz> {
    let line = text.lines().find(|l| l.trim_end().ends_with('*'))?;
    let value = line.split_whitespace().nth(1)?;
    let digits = value.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    digits.parse::<u32>().ok().map(Megahertz::new)
}

/// The most cores a cpuset list may name, so a hostile file cannot allocate without bound.
const MAX_CORES: u32 = 65_536;

/// `cpuset.cpus.effective`: `0-3,8,10-11`. An empty list is an empty set.
pub fn cpu_list(text: &str) -> Option<CoreSet> {
    let mut cores = Vec::new();
    for part in text.trim().split(',') {
        if part.is_empty() {
            continue;
        }
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (a.parse::<u32>().ok()?, b.parse::<u32>().ok()?),
            None => {
                let n = part.parse::<u32>().ok()?;
                (n, n)
            }
        };
        if b < a || b >= MAX_CORES {
            return None;
        }
        cores.extend(a..=b);
        if cores.len() > MAX_CORES as usize {
            return None;
        }
    }
    Some(CoreSet::new(cores))
}

/// `/proc/<pid>/status`: the real user id and the thread count.
pub fn status_detail(text: &str) -> Option<(Uid, u32)> {
    let (mut uid, mut threads) = (None, None);
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("Uid:") {
            uid = v
                .split_whitespace()
                .next()
                .and_then(|n| n.parse::<u32>().ok());
        } else if let Some(v) = line.strip_prefix("Threads:") {
            threads = v.trim().parse::<u32>().ok();
        }
    }
    Some((Uid::new(uid?), threads?))
}

/// What one DRM `fdinfo` file says about its client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrmClient {
    pub id: u64,
    /// The PCI address of the device, as the kernel writes it (`0000:c1:00.0`).
    pub pdev: String,
    /// Time every engine was busy, nanoseconds, summed.
    pub engine_ns: u64,
    pub memory: Option<Bytes>,
}

fn drm_size(value: &str) -> Option<u64> {
    let mut p = value.split_whitespace();
    let n = p.next()?.parse::<u64>().ok()?;
    let unit = match p.next() {
        None => 1u64,
        Some("KiB") => 1 << 10,
        Some("MiB") => 1 << 20,
        Some("GiB") => 1 << 30,
        Some(_) => return None,
    };
    n.checked_mul(unit)
}

/// `/proc/<pid>/fdinfo/<fd>` of a DRM file. `None` unless it has `drm-client-id` and
/// `drm-pdev`. Engine time is the sum of `drm-engine-<name>` (`drm-engine-capacity-*` is not
/// time). Memory is the sum of `drm-resident-*` if the driver has them, else of `drm-memory-*`.
pub fn drm_fdinfo(text: &str) -> Option<DrmClient> {
    let (mut id, mut pdev) = (None, None);
    let (mut engine, mut resident, mut memory) = (0u64, None::<u64>, None::<u64>);
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if key == "drm-client-id" {
            id = value.parse::<u64>().ok();
        } else if key == "drm-pdev" {
            pdev = Some(value.to_owned());
        } else if let Some(name) = key.strip_prefix("drm-engine-") {
            if !name.starts_with("capacity-")
                && let Some(ns) = value
                    .strip_suffix("ns")
                    .and_then(|v| v.trim().parse::<u64>().ok())
            {
                engine = engine.saturating_add(ns);
            }
        } else if key.starts_with("drm-resident-") {
            if let Some(b) = drm_size(value) {
                resident = Some(resident.unwrap_or(0).saturating_add(b));
            }
        } else if key.starts_with("drm-memory-")
            && let Some(b) = drm_size(value)
        {
            memory = Some(memory.unwrap_or(0).saturating_add(b));
        }
    }
    Some(DrmClient {
        id: id?,
        pdev: pdev?,
        engine_ns: engine,
        memory: resident.or(memory).map(Bytes::new),
    })
}

/// A device's name in `pci.ids`: the line `vvvv  Vendor` then, indented by one tab,
/// `dddd  Device`. Returns the device's name, or the vendor's with it when both are known
/// ("Advanced Micro Devices, Inc. [AMD/ATI] Strix [Radeon 890M]" is as the file writes it).
pub fn pci_name(text: &str, vendor: u16, device: u16) -> Option<String> {
    let v = format!("{vendor:04x}");
    let d = format!("{device:04x}");
    let mut in_vendor = false;
    for line in text.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if !line.starts_with('\t') {
            if in_vendor {
                return None;
            }
            in_vendor = line.starts_with(&v) && line.get(4..).is_some_and(|r| r.starts_with("  "));
        } else if in_vendor
            && !line.starts_with("\t\t")
            && let Some(rest) = line.strip_prefix('\t')
            && rest.starts_with(&d)
            && let Some(name) = rest.get(4..).and_then(|r| r.strip_prefix("  "))
        {
            return Some(name.trim().to_owned());
        }
    }
    None
}

/// A sysfs id like `0x1002`.
pub fn hex_id(text: &str) -> Option<u16> {
    u16::from_str_radix(text.trim().strip_prefix("0x")?, 16).ok()
}

/// `DRIVER=<name>` from a sysfs `device/uevent` file.
pub fn uevent_driver(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix("DRIVER="))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// `PCI_SLOT_NAME=<addr>` from a sysfs `device/uevent` file.
pub fn uevent_pci_slot(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix("PCI_SLOT_NAME="))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// `PCI_ID=VVVV:DDDD` from a sysfs `device/uevent` file.
pub fn uevent_pci_id(text: &str) -> Option<(u16, u16)> {
    let raw = text
        .lines()
        .find_map(|l| l.strip_prefix("PCI_ID="))
        .map(str::trim)?;
    let (v, d) = raw.split_once(':')?;
    Some((
        u16::from_str_radix(v, 16).ok()?,
        u16::from_str_radix(d, 16).ok()?,
    ))
}

/// `Model:` line from `/proc/driver/nvidia/gpus/<pdev>/information`.
pub fn nvidia_gpu_model(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix("Model:"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Whether a `/sys/class/powercap` directory name is a top-level Intel or AMD RAPL package
/// domain (`intel-rapl:0`, `amd-rapl:0`, `intel-rapl-mmio:0`) and not a subdomain
/// (`intel-rapl:0:0`).
pub fn is_rapl_package_dir(name: &str) -> bool {
    let rest = name
        .strip_prefix("intel-rapl:")
        .or_else(|| name.strip_prefix("amd-rapl:"))
        .or_else(|| name.strip_prefix("intel-rapl-mmio:"));
    rest.is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_digit()))
}

/// A RAPL `energy_uj` or `max_energy_range_uj` counter: microjoules.
pub fn energy_uj(text: &str) -> Option<u64> {
    text.trim().parse::<u64>().ok()
}

/// Microjoules elapsed between two RAPL readings, handling wrap-around when `max_range` is
/// known. Returns `None` if the counter jumped backwards without a plausible wrap.
pub fn rapl_delta_uj(prev: u64, cur: u64, max_range: Option<u64>) -> Option<u64> {
    if cur >= prev {
        Some(cur - prev)
    } else if let Some(max) = max_range
        && max >= prev
    {
        (max - prev).checked_add(cur)
    } else {
        None
    }
}
