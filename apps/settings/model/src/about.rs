//! About (`13l`): the image's version and the machine. The machine is read through
//! [`SystemInfo`], and every value is made from the text of a file by a pure function here.

use std::collections::BTreeSet;

use alder_view::{Label, Text, ViewError};

/// The size of the file system that holds the person's files, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskSpace {
    /// All of it.
    pub total: u64,
    /// What an ordinary user can still write.
    pub free: u64,
}

/// What the app can ask the machine. Each answer is a file's text as it stands, or `None` when it
/// cannot be read.
pub trait SystemInfo {
    /// `/etc/os-release`.
    fn os_release(&self) -> Option<String>;
    /// `/etc/machine-info`, where the pretty host name is.
    fn machine_info(&self) -> Option<String>;
    /// `/proc/sys/kernel/hostname`.
    fn host_name(&self) -> Option<String>;
    /// `/proc/cpuinfo`.
    fn cpu_info(&self) -> Option<String>;
    /// `/proc/meminfo`.
    fn mem_info(&self) -> Option<String>;
    /// The disk.
    fn disk(&self) -> Option<DiskSpace>;
}

/// A machine that answers what it is given.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FakeSystem {
    /// See [`SystemInfo::os_release`].
    pub os_release: Option<String>,
    /// See [`SystemInfo::machine_info`].
    pub machine_info: Option<String>,
    /// See [`SystemInfo::host_name`].
    pub host_name: Option<String>,
    /// See [`SystemInfo::cpu_info`].
    pub cpu_info: Option<String>,
    /// See [`SystemInfo::mem_info`].
    pub mem_info: Option<String>,
    /// See [`SystemInfo::disk`].
    pub disk: Option<DiskSpace>,
}

impl SystemInfo for FakeSystem {
    fn os_release(&self) -> Option<String> {
        self.os_release.clone()
    }
    fn machine_info(&self) -> Option<String> {
        self.machine_info.clone()
    }
    fn host_name(&self) -> Option<String> {
        self.host_name.clone()
    }
    fn cpu_info(&self) -> Option<String> {
        self.cpu_info.clone()
    }
    fn mem_info(&self) -> Option<String> {
        self.mem_info.clone()
    }
    fn disk(&self) -> Option<DiskSpace> {
        self.disk
    }
}

/// The machine as About shows it. What could not be read is absent, never a guess.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Machine {
    /// Alder's version.
    pub version: Option<String>,
    /// The device's name.
    pub name: Option<String>,
    /// Processor cores.
    pub cores: Option<u32>,
    /// Memory, in whole GB.
    pub memory_gb: Option<u64>,
    /// The disk.
    pub disk: Option<DiskSpace>,
}

impl Machine {
    /// Reads the machine through the port.
    pub fn read(system: &impl SystemInfo) -> Self {
        Self {
            version: system.os_release().as_deref().and_then(version),
            name: device_name(
                system.machine_info().as_deref(),
                system.host_name().as_deref(),
            ),
            cores: system.cpu_info().as_deref().and_then(cores),
            memory_gb: system.mem_info().as_deref().and_then(memory_gb),
            disk: system.disk(),
        }
    }
}

/// The value of `key` in a file of `KEY=value` lines, quotes taken off.
fn assigned<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.trim().split_once('='))
        .filter(|(name, _)| *name == key)
        .map(|(_, value)| value.trim().trim_matches(['"', '\'']))
        .rfind(|value| !value.is_empty())
}

/// The version to name: the image's own when it is a release of this `VERSION_ID`
/// ("26.12.1"), else the `VERSION_ID` ("26.12").
pub fn version(os_release: &str) -> Option<String> {
    let id = assigned(os_release, "VERSION_ID")?;
    let image = assigned(os_release, "IMAGE_VERSION")
        .filter(|image| image.strip_prefix(id).is_some_and(|r| r.starts_with('.')));
    Some(image.unwrap_or(id).to_owned())
}

/// The pretty name if the person gave one, else the host name.
pub fn device_name(machine_info: Option<&str>, host_name: Option<&str>) -> Option<String> {
    machine_info
        .and_then(|text| assigned(text, "PRETTY_HOSTNAME"))
        .or_else(|| host_name.map(str::trim).filter(|name| !name.is_empty()))
        .map(str::to_owned)
}

/// Physical cores: the distinct pairs of `physical id` and `core id`, or, where the kernel gives
/// none (many virtual and ARM machines), the number of processors.
pub fn cores(cpu_info: &str) -> Option<u32> {
    let mut pairs = BTreeSet::new();
    let mut processors: u32 = 0;
    let mut package = "";
    for line in cpu_info.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        match key.trim() {
            "processor" => processors = processors.saturating_add(1),
            "physical id" => package = value.trim(),
            "core id" => {
                pairs.insert((package, value.trim()));
            }
            _other => {}
        }
    }
    let cores = u32::try_from(pairs.len()).ok().filter(|n| *n > 0);
    cores.or(Some(processors).filter(|n| *n > 0))
}

/// `MemTotal` rounded up to whole GB of 1024³: the kernel keeps some back, so 32 GB fitted reads
/// as a little over 31.
pub fn memory_gb(mem_info: &str) -> Option<u64> {
    let kib: u64 = mem_info
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    Some(kib.div_ceil(1 << 20)).filter(|gb| *gb > 0)
}

/// A size as disks are sold: whole GB of 10⁹, or TB with one decimal from 1000 GB up.
pub fn disk_size(bytes: u64) -> String {
    const GB: u64 = 1_000_000_000;
    // Every divisor here is a constant above zero, so no division below can fail.
    let whole = bytes
        .saturating_add(GB.saturating_div(2))
        .saturating_div(GB);
    if whole < 1000 {
        return format!("{whole} GB");
    }
    let tenths = whole.saturating_add(50).saturating_div(100);
    let tb = tenths.saturating_div(10);
    match tenths.saturating_sub(tb.saturating_mul(10)) {
        0 => format!("{tb} TB"),
        rest => format!("{tb}.{rest} TB"),
    }
}

/// One line of "This computer".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact {
    /// What it is.
    pub title: Text,
    /// What this machine has.
    pub value: Text,
}

/// The row that opens the folder of settings files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderRow {
    /// The row's title.
    pub title: Text,
    /// The line under it.
    pub hint: Text,
    /// The row's name for assistive technology.
    pub label: Label,
}

/// The About page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    /// "Alder 26.12".
    pub title: Text,
    /// "Running on …".
    pub running_on: Option<Text>,
    /// This computer.
    pub facts: Vec<Fact>,
    /// Settings files.
    pub folder: FolderRow,
}

pub(crate) fn view(machine: Option<&Machine>) -> Result<About, ViewError> {
    let none = Machine::default();
    let machine = machine.unwrap_or(&none);
    let fact = |title: &str, value: Option<String>| {
        value.map(|value| Fact {
            title: Text::new(title),
            value: Text::new(value),
        })
    };
    let cores = machine.cores.map(|n| match n {
        1 => "1 core".to_owned(),
        n => format!("{n} cores"),
    });
    let disk = machine
        .disk
        .map(|d| format!("{}, {} free", disk_size(d.total), disk_size(d.free)));
    Ok(About {
        title: Text::new(match &machine.version {
            Some(version) => format!("Alder {version}"),
            None => "Alder".to_owned(),
        }),
        running_on: machine
            .name
            .as_ref()
            .map(|name| Text::new(format!("Running on {name}"))),
        facts: [
            fact("Device name", machine.name.clone()),
            fact("Processor", cores),
            fact("Memory", machine.memory_gb.map(|gb| format!("{gb} GB"))),
            fact("Disk", disk),
        ]
        .into_iter()
        .flatten()
        .collect(),
        folder: FolderRow {
            title: Text::new("Open the settings folder"),
            hint: Text::new(
                "Plain text in ~/.config/alder, one file for each part of the desk. Edit them by \
                 hand or keep them in a repository.",
            ),
            label: Label::new("Open the settings folder")?,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_the_images_release_of_this_version() {
        let os = |image: &str| format!("VERSION_ID=26.12\nIMAGE_VERSION={image}\n");
        assert_eq!(version(&os("26.12.1")).as_deref(), Some("26.12.1"));
        assert_eq!(version(&os("main-4593b726")).as_deref(), Some("26.12"));
        assert_eq!(version(&os("26.123")).as_deref(), Some("26.12"));
        assert_eq!(version("VERSION_ID=\"26.12\"\n").as_deref(), Some("26.12"));
        assert_eq!(version("NAME=x\n"), None);
    }

    #[test]
    fn the_pretty_name_wins() {
        let pretty = "PRETTY_HOSTNAME=\"Rowan’s laptop\"\n";
        assert_eq!(
            device_name(Some(pretty), Some("alder\n")).as_deref(),
            Some("Rowan’s laptop")
        );
        assert_eq!(
            device_name(Some(""), Some("alder\n")).as_deref(),
            Some("alder")
        );
        assert_eq!(device_name(None, Some("  ")), None);
    }

    #[test]
    fn cores_are_counted_once_however_many_threads() {
        let thread = |p: u8, package: u8, core: u8| {
            format!("processor\t: {p}\nphysical id\t: {package}\ncore id\t\t: {core}\n\n")
        };
        let two = [thread(0, 0, 0), thread(1, 0, 0), thread(2, 1, 0)].concat();
        assert_eq!(cores(&two), Some(2));
        assert_eq!(cores("processor : 0\nprocessor : 1\n"), Some(2));
        assert_eq!(cores(""), None);
    }

    #[test]
    fn memory_and_disks_read_as_they_are_sold() {
        assert_eq!(memory_gb("MemTotal:       32617236 kB\n"), Some(32));
        assert_eq!(memory_gb("MemTotal: 8146000 kB\n"), Some(8));
        assert_eq!(memory_gb("MemTotal: lots\n"), None);
        assert_eq!(disk_size(512_110_190_592), "512 GB");
        assert_eq!(disk_size(1_000_204_886_016), "1 TB");
        assert_eq!(disk_size(2_500_000_000_000), "2.5 TB");
        assert_eq!(disk_size(0), "0 GB");
    }

    proptest::proptest! {
        #[test]
        fn no_text_makes_a_parser_fail(text in ".{0,200}", bytes in 0_u64..) {
            let _ = (version(&text), device_name(Some(&text), Some(&text)), cores(&text));
            let _ = (memory_gb(&format!("MemTotal:{text}")), disk_size(bytes));
        }
    }
}
