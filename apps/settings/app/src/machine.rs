//! The machine behind About's port: a few files of `/etc` and `/proc`, and the disk under `/var`,
//! where the person's files are (on an image-based system `/` is the image itself).

use alder_settings_model::{DiskSpace, SystemInfo};
use libadwaita::gio;
use libadwaita::gio::prelude::*;

pub struct Machine;

fn read(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

impl SystemInfo for Machine {
    fn os_release(&self) -> Option<String> {
        read("/etc/os-release")
    }
    fn machine_info(&self) -> Option<String> {
        read("/etc/machine-info")
    }
    fn host_name(&self) -> Option<String> {
        read("/proc/sys/kernel/hostname")
    }
    fn cpu_info(&self) -> Option<String> {
        read("/proc/cpuinfo")
    }
    fn mem_info(&self) -> Option<String> {
        read("/proc/meminfo")
    }
    fn disk(&self) -> Option<DiskSpace> {
        let info = gio::File::for_path("/var")
            .query_filesystem_info("filesystem::size,filesystem::free", gio::Cancellable::NONE)
            .ok()?;
        Some(DiskSpace {
            total: info.attribute_uint64("filesystem::size"),
            free: info.attribute_uint64("filesystem::free"),
        })
    }
}
