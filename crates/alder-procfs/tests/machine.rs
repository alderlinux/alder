//! `MachineFs` against fixture trees: the conformance suite, absent-is-not-zero for every
//! optional file, total parsers, and the warn-once rule.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use alder_proc::machine::*;
use alder_proc::{Millis, ProcSnapshot, conformance};
use alder_procfs::machine_parse as mp;
use alder_procfs::{MachineFs, ProcFs};
use proptest::prelude::*;

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

/// A machine with everything: an AMD card, a processor sensor, an NVMe drive, zram, power.
fn full(proc: &Path, sys: &Path) {
    put(
        proc,
        "stat",
        "cpu  100 0 100 700 100 0 0 0 0 0\ncpu0 50 0 50 350 50 0 0 0 0 0\ncpu1 50 0 50 350 50 0 0 0 0 0\nintr 1\n",
    );
    put(proc, "uptime", "123.45 200.00\n");
    put(
        proc,
        "meminfo",
        "MemTotal: 16000 kB\nMemFree: 1 kB\nMemAvailable: 8000 kB\nCached: 3000 kB\nSwapTotal: 100 kB\nSwapFree: 40 kB\nSReclaimable: 500 kB\n",
    );
    put(
        proc,
        "pressure/memory",
        "some avg10=1.50 avg60=0.00 avg300=0.00 total=1\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=1\n",
    );
    put(
        proc,
        "diskstats",
        "   8       0 sda 1 0 100 0 1 0 200 0 0 0 0\n   8       1 sda1 1 0 100 0 1 0 200 0 0 0 0\n   7       0 loop0 1 0 999 0 1 0 999 0 0 0 0\n",
    );
    put(
        proc,
        "net/dev",
        "Inter-|   Receive\n face |bytes\n    lo: 5 1 0 0 0 0 0 0 5 1 0 0 0 0 0 0\n  eth0: 1000 1 0 0 0 0 0 0 2000 1 0 0 0 0 0 0\n",
    );
    put(sys, "block/sda/size", "1\n");
    put(sys, "block/loop0/size", "1\n");
    put(sys, "block/zram0/mm_stat", "4096 1024 2048 0 0 0 0 0\n");
    put(
        sys,
        "devices/system/cpu/cpu0/cpufreq/scaling_cur_freq",
        "2000000\n",
    );
    put(
        sys,
        "devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq",
        "4500000\n",
    );
    put(
        sys,
        "devices/system/cpu/cpu1/cpufreq/scaling_cur_freq",
        "3000000\n",
    );
    put(
        sys,
        "devices/system/cpu/cpu1/cpufreq/cpuinfo_max_freq",
        "4500000\n",
    );
    put(sys, "class/hwmon/hwmon0/name", "k10temp\n");
    put(sys, "class/hwmon/hwmon0/temp1_input", "55000\n");
    put(sys, "class/hwmon/hwmon1/name", "nvme\n");
    put(sys, "class/hwmon/hwmon1/temp1_input", "40000\n");
    fs::create_dir_all(sys.join("devices/nvme0")).unwrap();
    symlink(
        sys.join("devices/nvme0"),
        sys.join("class/hwmon/hwmon1/device"),
    )
    .unwrap();
    put(sys, "class/hwmon/hwmon2/name", "amdgpu\n");
    put(sys, "class/hwmon/hwmon2/temp1_input", "60000\n");
    put(sys, "class/hwmon/hwmon3/name", "acpi\n");
    put(sys, "class/hwmon/hwmon3/power1_average", "12500000\n");
    // The card.
    let dev = sys.join("devices/pci0000:00/0000:c1:00.0");
    fs::create_dir_all(&dev).unwrap();
    fs::create_dir_all(sys.join("drivers/amdgpu")).unwrap();
    fs::create_dir_all(sys.join("class/drm/card0")).unwrap();
    symlink(&dev, sys.join("class/drm/card0/device")).unwrap();
    symlink(sys.join("drivers/amdgpu"), dev.join("driver")).unwrap();
    fs::write(dev.join("vendor"), "0x1002\n").unwrap();
    fs::write(dev.join("device"), "0x150e\n").unwrap();
    fs::write(dev.join("gpu_busy_percent"), "37\n").unwrap();
    fs::write(dev.join("mem_info_vram_used"), "1000\n").unwrap();
    fs::write(dev.join("mem_info_vram_total"), "4000\n").unwrap();
    fs::write(
        dev.join("pp_dpm_sclk"),
        "0: 800Mhz\n1: 1500Mhz *\n2: 2000Mhz\n",
    )
    .unwrap();
    // A client holding the card twice, and one on another device.
    put(
        proc,
        "10/stat",
        "10 (game) S 1 1 1 0 -1 0 0 0 0 0 5 6 0 0 20 0 1 0 777 1 1 1\n",
    );
    let info = "pos:\t0\ndrm-driver:\tamdgpu\ndrm-pdev:\t0000:c1:00.0\ndrm-client-id:\t42\ndrm-engine-gfx:\t5000 ns\ndrm-engine-capacity-gfx:\t1\ndrm-memory-vram:\t2 KiB\n";
    put(proc, "10/fdinfo/3", info);
    put(proc, "10/fdinfo/4", info);
    put(
        proc,
        "10/fdinfo/5",
        "drm-pdev:\t0000:ff:00.0\ndrm-client-id:\t43\n",
    );
    fs::create_dir_all(proc.join("10/fd")).unwrap();
    for fd in ["3", "4", "5"] {
        symlink("/dev/dri/renderD128", proc.join("10/fd").join(fd)).unwrap();
    }
    put(
        sys,
        "../pci.ids",
        "# comment\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t150e  Strix [Radeon 890M]\n\t150f  Other\n8086  Intel\n",
    );
}

fn machine(dir: &Path) -> MachineFs {
    let mut t = 0u64;
    MachineFs::new(dir.join("proc"), dir.join("sys"))
        .with_pci_ids(dir.join("pci.ids"))
        .with_clock(move || {
            t += 1000;
            Millis::new(t)
        })
}

fn tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("proc")).unwrap();
    fs::create_dir_all(dir.path().join("sys")).unwrap();
    full(&dir.path().join("proc"), &dir.path().join("sys"));
    fs::rename(dir.path().join("pci.ids"), dir.path().join("pci.ids")).ok();
    fs::rename(
        dir.path().join("sys/../pci.ids"),
        dir.path().join("pci.ids"),
    )
    .ok();
    dir
}

#[test]
fn a_full_machine_reads_everything() {
    let dir = tree();
    let r = machine(dir.path()).read().unwrap();
    assert_eq!(r.processor.total.total.get(), 1000);
    assert_eq!(r.processor.total.busy.get(), 200);
    assert_eq!(r.processor.cores.len(), 2);
    assert_eq!(r.processor.speed, Some(Megahertz::new(2500)));
    assert_eq!(r.processor.max_speed, Some(Megahertz::new(4500)));
    assert_eq!(r.processor.uptime, Some(Millis::new(123_450)));
    assert_eq!(r.memory.total.get(), 16_000 * 1024);
    assert_eq!(r.memory.cache.get(), 3_500 * 1024);
    assert_eq!(r.memory.swap.unwrap().free.get(), 40 * 1024);
    assert_eq!(r.memory.zram.unwrap().stored.get(), 4096);
    assert!(matches!(r.memory.pressure, Some(Pressure::Some(l)) if l.get() == 150));
    let s = r.storage.unwrap();
    assert_eq!(s.read.get(), 100 * 512);
    assert_eq!(s.written.get(), 200 * 512);
    assert_eq!(r.network.len(), 1);
    assert_eq!(r.network[0].name, "eth0");
    let sensors: Vec<_> = r.temperatures.iter().map(|t| t.sensor.clone()).collect();
    assert_eq!(
        sensors,
        vec![
            Sensor::Processor,
            Sensor::Drive("nvme0".into()),
            Sensor::Graphics
        ]
    );
    assert_eq!(r.power, Some(Milliwatts::new(12_500)));
    let g = r.graphics.unwrap();
    assert_eq!(g.driver, "amdgpu");
    assert_eq!(g.device.as_deref(), Some("Strix [Radeon 890M]"));
    assert_eq!(g.usage, GpuUse::Percent(Percent::new(37).unwrap()));
    assert_eq!(g.memory_total.unwrap().get(), 4000);
    assert_eq!(g.speed, Some(Megahertz::new(1500)));
    assert_eq!(g.clients.len(), 1, "one client, counted once");
    assert_eq!(g.clients[0].busy.get(), 5000);
    assert_eq!(g.clients[0].memory.unwrap().get(), 2048);
}

#[test]
fn it_passes_the_conformance_suite() {
    let dir = tree();
    let mut procs = ProcFs::new(dir.path().join("proc"));
    let snapshot: ProcSnapshot = alder_proc::Procs::snapshot(&mut procs).unwrap();
    assert_eq!(
        conformance::machine(&mut machine(dir.path()), &snapshot),
        Ok(())
    );
}

#[test]
fn each_optional_file_removed_in_turn_leaves_its_reading_absent_not_zero() {
    let optional = [
        "proc/uptime",
        "proc/pressure/memory",
        "proc/diskstats",
        "proc/net/dev",
        "sys/block/zram0/mm_stat",
        "sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq",
        "sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq",
        "sys/devices/system/cpu/cpu1/cpufreq/scaling_cur_freq",
        "sys/devices/system/cpu/cpu1/cpufreq/cpuinfo_max_freq",
        "sys/class/hwmon/hwmon0/temp1_input",
        "sys/class/hwmon/hwmon1/temp1_input",
        "sys/class/hwmon/hwmon2/temp1_input",
        "sys/class/hwmon/hwmon3/power1_average",
        "sys/class/drm/card0/device/gpu_busy_percent",
        "sys/class/drm/card0/device/mem_info_vram_used",
        "sys/class/drm/card0/device/mem_info_vram_total",
        "sys/class/drm/card0/device/pp_dpm_sclk",
        "sys/class/drm/card0/device/vendor",
        "pci.ids",
        "proc/10/fdinfo/3",
    ];
    for rel in optional {
        let dir = tree();
        fs::remove_file(dir.path().join(rel)).unwrap();
        let r = machine(dir.path())
            .read()
            .unwrap_or_else(|e| panic!("{rel}: {e}"));
        match rel {
            "proc/uptime" => assert!(r.processor.uptime.is_none(), "{rel}"),
            "proc/pressure/memory" => assert!(r.memory.pressure.is_none(), "{rel}"),
            "proc/diskstats" => assert!(r.storage.is_none(), "{rel}"),
            "proc/net/dev" => assert!(r.network.is_empty(), "{rel}"),
            "sys/block/zram0/mm_stat" => assert!(r.memory.zram.is_none(), "{rel}"),
            "sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq"
            | "sys/devices/system/cpu/cpu1/cpufreq/scaling_cur_freq" => {
                // The other core still reports; the figure is its alone, never a zero average.
                assert_eq!(r.processor.speed.map(|s| s.get() > 0), Some(true), "{rel}");
            }
            "sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq"
            | "sys/devices/system/cpu/cpu1/cpufreq/cpuinfo_max_freq" => {
                assert_eq!(r.processor.max_speed, Some(Megahertz::new(4500)), "{rel}");
            }
            "sys/class/hwmon/hwmon0/temp1_input" => {
                assert!(
                    !r.temperatures.iter().any(|t| t.sensor == Sensor::Processor),
                    "{rel}"
                );
            }
            "sys/class/hwmon/hwmon1/temp1_input" => {
                assert!(
                    !r.temperatures
                        .iter()
                        .any(|t| matches!(t.sensor, Sensor::Drive(_))),
                    "{rel}"
                );
            }
            "sys/class/hwmon/hwmon2/temp1_input" => {
                assert!(
                    !r.temperatures.iter().any(|t| t.sensor == Sensor::Graphics),
                    "{rel}"
                );
            }
            "sys/class/hwmon/hwmon3/power1_average" => assert!(r.power.is_none(), "{rel}"),
            "sys/class/drm/card0/device/gpu_busy_percent" => {
                let g = r.graphics.unwrap();
                assert!(matches!(g.usage, GpuUse::EngineTime { .. }), "{rel}");
            }
            "sys/class/drm/card0/device/mem_info_vram_used" => {
                assert!(r.graphics.unwrap().memory_used.is_none(), "{rel}");
            }
            "sys/class/drm/card0/device/mem_info_vram_total" => {
                assert!(r.graphics.unwrap().memory_total.is_none(), "{rel}");
            }
            "sys/class/drm/card0/device/pp_dpm_sclk" => {
                assert!(r.graphics.unwrap().speed.is_none(), "{rel}");
            }
            "sys/class/drm/card0/device/vendor" | "pci.ids" => {
                assert!(r.graphics.unwrap().device.is_none(), "{rel}");
            }
            "proc/10/fdinfo/3" => {
                // fd 4 is the same client, so it is still counted once.
                assert_eq!(r.graphics.unwrap().clients.len(), 1, "{rel}");
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn no_driver_means_no_graphics_and_a_vm_has_no_sensors() {
    let dir = tree();
    fs::remove_file(dir.path().join("sys/class/drm/card0/device/driver")).unwrap();
    for h in ["hwmon0", "hwmon1", "hwmon2", "hwmon3"] {
        fs::remove_dir_all(dir.path().join("sys/class/hwmon").join(h)).unwrap();
    }
    fs::remove_dir_all(dir.path().join("sys/devices/system/cpu")).unwrap();
    let r = machine(dir.path()).read().unwrap();
    assert!(r.graphics.is_none() && r.power.is_none() && r.temperatures.is_empty());
    assert!(r.processor.speed.is_none() && r.processor.max_speed.is_none());
}

#[test]
fn the_required_files_fail_the_reading() {
    for rel in ["proc/stat", "proc/meminfo"] {
        let dir = tree();
        fs::remove_file(dir.path().join(rel)).unwrap();
        assert!(machine(dir.path()).read().is_err(), "{rel}");
    }
    let dir = tree();
    fs::write(dir.path().join("proc/stat"), "garbage").unwrap();
    assert_eq!(
        machine(dir.path()).read().unwrap_err(),
        alder_proc::ProcError::Malformed
    );
}

#[test]
fn a_sensor_out_of_range_is_not_a_reading() {
    let dir = tree();
    fs::write(
        dir.path().join("sys/class/hwmon/hwmon0/temp1_input"),
        "999000\n",
    )
    .unwrap();
    let r = machine(dir.path()).read().unwrap();
    assert!(!r.temperatures.iter().any(|t| t.sensor == Sensor::Processor));
}

#[test]
fn the_processor_falls_back_to_thermal_zones() {
    let dir = tree();
    fs::remove_dir_all(dir.path().join("sys/class/hwmon/hwmon0")).unwrap();
    put(
        &dir.path().join("sys"),
        "class/thermal/thermal_zone0/type",
        "acpitz\n",
    );
    put(
        &dir.path().join("sys"),
        "class/thermal/thermal_zone0/temp",
        "47000\n",
    );
    put(
        &dir.path().join("sys"),
        "class/thermal/thermal_zone1/type",
        "x86_pkg_temp\n",
    );
    put(
        &dir.path().join("sys"),
        "class/thermal/thermal_zone1/temp",
        "51000\n",
    );
    let r = machine(dir.path()).read().unwrap();
    let cpu = r
        .temperatures
        .iter()
        .find(|t| t.sensor == Sensor::Processor)
        .unwrap();
    assert_eq!(cpu.value.get(), 51_000, "x86_pkg_temp before acpitz");
}

#[test]
fn coretemp_uses_the_package_input() {
    let dir = tree();
    let sys = dir.path().join("sys");
    put(&sys, "class/hwmon/hwmon0/name", "coretemp\n");
    put(&sys, "class/hwmon/hwmon0/temp1_label", "Core 0\n");
    put(&sys, "class/hwmon/hwmon0/temp1_input", "30000\n");
    put(&sys, "class/hwmon/hwmon0/temp2_label", "Package id 0\n");
    put(&sys, "class/hwmon/hwmon0/temp2_input", "65000\n");
    let r = machine(dir.path()).read().unwrap();
    let cpu = r
        .temperatures
        .iter()
        .find(|t| t.sensor == Sensor::Processor)
        .unwrap();
    assert_eq!(cpu.value.get(), 65_000);
}

#[test]
fn details_and_cpusets() {
    let dir = tree();
    put(
        &dir.path().join("proc"),
        "10/status",
        "Name:\tgame\nUid:\t1000\t1000\t1000\t1000\nThreads:\t7\n",
    );
    let mut p = ProcFs::new(dir.path().join("proc"));
    let d = alder_proc::Procs::details(&mut p).unwrap();
    assert_eq!(d.len(), 1);
    let one = d.values().next().unwrap();
    assert_eq!((one.owner.get(), one.threads), (1000, 7));
    // A process whose folder cannot be read has none.
    assert!(alder_proc::Procs::folders(&mut p).unwrap().is_empty());
    std::os::unix::fs::symlink("/var/home/test/code", dir.path().join("proc/10/cwd")).unwrap();
    let folders = alder_proc::Procs::folders(&mut p).unwrap();
    assert_eq!(
        folders.values().collect::<Vec<_>>(),
        [std::path::Path::new("/var/home/test/code")]
    );

    let cg = dir.path().join("cg");
    put(&cg, "a/cpuset.cpus.effective", "0-3,8\n");
    put(&cg, "a/b/cpu.stat", "usage_usec 1\n");
    let mut c = alder_procfs::CgroupFs::new(&cg, alder_proc::CgroupPath::root());
    let sets = alder_proc::Cgroups::cpusets(&mut c).unwrap();
    assert_eq!(
        sets.len(),
        1,
        "a cgroup without the file has no known cores"
    );
    assert_eq!(sets.values().next().unwrap().cores(), &[0, 1, 2, 3, 8]);
}

#[test]
fn parsers_on_known_text() {
    assert_eq!(
        mp::pressure("some avg10=0.00 avg60=0.00\n"),
        Some(Pressure::None)
    );
    assert_eq!(mp::pressure("full avg10=1.00\n"), None);
    assert_eq!(mp::uptime("5.5 1.0"), Some(Millis::new(5500)));
    assert_eq!(mp::cpu_list("0-2,5\n").unwrap().cores(), &[0, 1, 2, 5]);
    assert!(mp::cpu_list("3-1").is_none());
    assert!(mp::cpu_list("0-99999999").is_none());
    assert_eq!(
        mp::dpm_current("0: 500Mhz\n1: 900Mhz *\n"),
        Some(Megahertz::new(900))
    );
    assert_eq!(mp::temp_input("-41000"), None);
    assert!(mp::temp_input("-40000").is_some());
    assert_eq!(
        mp::zram_mm_stat("1 2 3"),
        Some(Zram {
            stored: alder_proc::Bytes::new(1),
            compressed: alder_proc::Bytes::new(2)
        })
    );
    assert!(mp::meminfo("MemTotal: 1 kB\n").is_err());
    assert_eq!(
        mp::uevent_driver("DRIVER=nvidia\nPCI_ID=10DE:2684\nPCI_SLOT_NAME=0000:01:00.0\n")
            .as_deref(),
        Some("nvidia")
    );
    assert_eq!(
        mp::uevent_pci_slot("DRIVER=nvidia\nPCI_SLOT_NAME=0000:01:00.0\n").as_deref(),
        Some("0000:01:00.0")
    );
    assert_eq!(
        mp::uevent_pci_id("DRIVER=nvidia\nPCI_ID=10DE:2684\n"),
        Some((0x10de, 0x2684))
    );
    assert_eq!(
        mp::nvidia_gpu_model("Model: \t\t NVIDIA GeForce RTX 4090\nIRQ: 142\n").as_deref(),
        Some("NVIDIA GeForce RTX 4090")
    );
    assert!(mp::is_rapl_package_dir("intel-rapl:0"));
    assert!(mp::is_rapl_package_dir("amd-rapl:0"));
    assert!(!mp::is_rapl_package_dir("intel-rapl:0:0"));
    assert!(!mp::is_rapl_package_dir("intel-rapl"));
    assert_eq!(mp::rapl_delta_uj(100, 350, Some(1000)), Some(250));
    assert_eq!(mp::rapl_delta_uj(900, 100, Some(1000)), Some(200));
    assert_eq!(mp::rapl_delta_uj(900, 100, None), None);
}

#[test]
fn nvidia_gpu_is_detected_from_uevent_and_proc_driver_or_pci_ids() {
    let dir = tempfile::tempdir().unwrap();
    let proc = dir.path().join("proc");
    let sys = dir.path().join("sys");
    put(&proc, "stat", "cpu 10 0 10 80 0 0 0 0\n");
    put(
        &proc,
        "meminfo",
        "MemTotal: 16000 kB\nMemAvailable: 8000 kB\nCached: 1000 kB\n",
    );
    // NVIDIA card with uevent (no driver symlink) and /proc/driver/nvidia/gpus/<pdev>/information.
    let dev = sys.join("devices/pci0000:00/0000:01:00.0");
    fs::create_dir_all(&dev).unwrap();
    fs::create_dir_all(sys.join("class/drm/card0")).unwrap();
    symlink(&dev, sys.join("class/drm/card0/device")).unwrap();
    fs::write(
        dev.join("uevent"),
        "DRIVER=nvidia\nPCI_CLASS=30000\nPCI_ID=10DE:2684\nPCI_SLOT_NAME=0000:01:00.0\n",
    )
    .unwrap();
    put(&sys, "class/hwmon/hwmon0/name", "nvidia\n");
    put(&sys, "class/hwmon/hwmon0/temp1_input", "58000\n");
    put(
        &proc,
        "driver/nvidia/gpus/0000:01:00.0/information",
        "Model: \t\t NVIDIA GeForce RTX 4090\nBus Location: \t 0000:01:00.0\n",
    );
    put(
        dir.path(),
        "pci.ids",
        "10de  NVIDIA Corporation\n\t2684  AD102 [GeForce RTX 4090]\n",
    );

    let r = machine(dir.path()).read().unwrap();
    let g = r.graphics.expect("nvidia gpu detected");
    assert_eq!(g.driver, "nvidia");
    assert_eq!(g.device.as_deref(), Some("NVIDIA GeForce RTX 4090"));
    assert!(!g.memory_shared, "discrete GPU memory is not shared");
    let gpu_temp = r
        .temperatures
        .iter()
        .find(|t| t.sensor == Sensor::Graphics)
        .expect("nvidia hwmon temp");
    assert_eq!(gpu_temp.value.get(), 58_000);

    // Without /proc/driver/nvidia/gpus/.../information, fall back to cached pci.ids via PCI_ID.
    fs::remove_file(proc.join("driver/nvidia/gpus/0000:01:00.0/information")).unwrap();
    let r2 = machine(dir.path()).read().unwrap();
    let g2 = r2.graphics.expect("nvidia gpu via pci.ids");
    assert_eq!(g2.driver, "nvidia");
    assert_eq!(g2.device.as_deref(), Some("AD102 [GeForce RTX 4090]"));
}

#[test]
fn rapl_package_power_is_preferred_over_hwmon_and_skips_subdomains() {
    let dir = tree();
    let sys = dir.path().join("sys");
    // hwmon3 reports 12.5 W (12500 mW); RAPL reports 20 W (20_000_000 uJ over 1000 ms).
    // A subdomain (intel-rapl:0:0) must not be double-counted.
    put(&sys, "class/powercap/intel-rapl:0/name", "package-0\n");
    put(&sys, "class/powercap/intel-rapl:0/energy_uj", "100000000\n");
    put(
        &sys,
        "class/powercap/intel-rapl:0/max_energy_range_uj",
        "262143328850\n",
    );
    put(&sys, "class/powercap/intel-rapl:0:0/name", "core\n");
    put(
        &sys,
        "class/powercap/intel-rapl:0:0/energy_uj",
        "50000000\n",
    );

    let mut m = machine(dir.path());
    // Tick 1 records RAPL baseline and falls back to hwmon while delta is unavailable.
    let r1 = m.read().unwrap();
    assert_eq!(r1.power, Some(Milliwatts::new(12_500)));

    // Advance package energy by 20_000_000 uJ over 1000 ms => 20_000 mW (20 W).
    put(&sys, "class/powercap/intel-rapl:0/energy_uj", "120000000\n");
    put(
        &sys,
        "class/powercap/intel-rapl:0:0/energy_uj",
        "65000000\n",
    );
    let r2 = m.read().unwrap();
    assert_eq!(r2.power, Some(Milliwatts::new(20_000)));
}

#[test]
fn pci_ids_is_cached_and_drm_clients_do_not_rescan_proc_every_tick() {
    let dir = tree();
    let mut m = machine(dir.path());
    let r1 = m.read().unwrap();
    assert_eq!(
        r1.graphics.as_ref().and_then(|g| g.device.as_deref()),
        Some("Strix [Radeon 890M]")
    );
    assert_eq!(r1.graphics.as_ref().unwrap().clients.len(), 1);
    assert_eq!(r1.graphics.as_ref().unwrap().clients[0].busy.get(), 5000);

    // Delete pci.ids on disk: cached name must still be returned without re-reading.
    fs::remove_file(dir.path().join("pci.ids")).unwrap();
    // Update existing DRM client's fdinfo: intermediate tick refreshes it directly.
    put(
        &dir.path().join("proc"),
        "10/fdinfo/3",
        "drm-driver:\tamdgpu\ndrm-pdev:\t0000:c1:00.0\ndrm-client-id:\t42\ndrm-engine-gfx:\t9000 ns\ndrm-memory-vram:\t2 KiB\n",
    );
    put(
        &dir.path().join("proc"),
        "10/fdinfo/4",
        "drm-driver:\tamdgpu\ndrm-pdev:\t0000:c1:00.0\ndrm-client-id:\t42\ndrm-engine-gfx:\t9000 ns\ndrm-memory-vram:\t2 KiB\n",
    );
    // Add a brand-new process 20 holding a DRM fd: intermediate tick (< 5s) must NOT walk all of /proc/*/fd.
    put(
        &dir.path().join("proc"),
        "20/stat",
        "20 (newgame) S 1 1 1 0 -1 0 0 0 0 0 5 6 0 0 20 0 1 0 888 1 1 1\n",
    );
    put(
        &dir.path().join("proc"),
        "20/fdinfo/3",
        "drm-driver:\tamdgpu\ndrm-pdev:\t0000:c1:00.0\ndrm-client-id:\t99\ndrm-engine-gfx:\t1200 ns\n",
    );
    fs::create_dir_all(dir.path().join("proc/20/fd")).unwrap();
    symlink("/dev/dri/renderD128", dir.path().join("proc/20/fd/3")).unwrap();

    // Tick 2 (t = 2000 ms, 1s since scan): cached pci.ids works, pid 10 updated, pid 20 not yet scanned.
    let r2 = m.read().unwrap();
    let g2 = r2.graphics.unwrap();
    assert_eq!(g2.device.as_deref(), Some("Strix [Radeon 890M]"));
    assert_eq!(g2.clients.len(), 1);
    assert_eq!(g2.clients[0].busy.get(), 9000);

    // Advance past the 5s rescan interval (ticks at 3000, 4000, 5000, 6000 ms).
    for _ in 0..3 {
        let _ = m.read().unwrap();
    }
    let r6 = m.read().unwrap();
    assert_eq!(
        r6.graphics.unwrap().clients.len(),
        2,
        "rescan after 5s discovers new DRM client"
    );
}

proptest! {
    #[test]
    fn no_machine_parser_panics_on_text(text in "(?s).{0,400}") {
        let _ = mp::proc_stat(&text);
        let _ = mp::meminfo(&text);
        let _ = mp::pressure(&text);
        let _ = mp::uptime(&text);
        let _ = mp::diskstats(&text, |_| true);
        let _ = mp::net_dev(&text);
        let _ = mp::zram_mm_stat(&text);
        let _ = mp::freq_khz(&text);
        let _ = mp::temp_input(&text);
        let _ = mp::power_average(&text);
        let _ = mp::percent(&text);
        let _ = mp::byte_count(&text);
        let _ = mp::dpm_current(&text);
        let _ = mp::cpu_list(&text);
        let _ = mp::status_detail(&text);
        let _ = mp::drm_fdinfo(&text);
        let _ = mp::pci_name(&text, 0x1002, 0x150e);
        let _ = mp::hex_id(&text);
        let _ = mp::uevent_driver(&text);
        let _ = mp::uevent_pci_slot(&text);
        let _ = mp::uevent_pci_id(&text);
        let _ = mp::nvidia_gpu_model(&text);
        let _ = mp::is_rapl_package_dir(&text);
        let _ = mp::energy_uj(&text);
    }

    #[test]
    fn numeric_noise_never_panics(nums in proptest::collection::vec(any::<u64>(), 0..40)) {
        let line = nums.iter().map(u64::to_string).collect::<Vec<_>>().join(" ");
        let _ = mp::proc_stat(&format!("cpu {line}\ncpu0 {line}\n"));
        let _ = mp::diskstats(&format!("8 0 sda {line}\n"), |_| true);
        let _ = mp::net_dev(&format!("eth0: {line}\n"));
        let _ = mp::meminfo(&format!("MemTotal: {} kB\nMemAvailable: {} kB\nCached: {} kB\n", nums.first().unwrap_or(&0), nums.get(1).unwrap_or(&0), nums.get(2).unwrap_or(&0)));
    }

    #[test]
    fn a_temperature_the_parser_returns_is_in_range(raw in any::<i64>()) {
        if let Some(t) = mp::temp_input(&raw.to_string()) {
            prop_assert!((-40_000..=150_000).contains(&t.get()));
        }
    }
}
