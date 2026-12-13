# Monitor: where each reading comes from, probed

Evidence for [#751](https://github.com/alderlinux/alder/issues/751): one row for every source the
[Monitor RFC](../../../rfcs/2026-12-12-alder-monitor.md) marked with a dagger (not probed when the
RFC was drafted).

**Machines probed.**

- **VM**: the development VM, Fedora 45, kernel `7.3.8-300.fc45.x86_64`, QEMU `q35`, 8 cores, virtio GPU.
- **WSL2**: the author's workstation (Ubuntu under WSL2), kernel `6.18.58.1-microsoft-standard-WSL2`,
  32 logical processors. A virtual machine too: it has no sensors, no cpufreq and no real GPU.
- **Reference machines**: *not probed.* The polish programme names them, but neither is reachable from the
  environment this was run in, and no machine with a physical sensor, a battery or an AMD or Intel GPU was
  available. Every row below that says "needs hardware" is tested only against fixture trees written from the
  kernel's documentation (`crates/alder-procfs/tests/machine.rs`). To fill the gap, run
  [`probe.sh`](probe.sh) on each reference machine and paste its output here, and
  `cargo run -p alder-procfs --example read_machine` to see what the adapter makes of it.

The adapter (`alder_procfs::MachineFs`) was also run for real on both probed machines; its output is in the
last section.

| Source (RFC row) | Path that exists | Sample value or "absent" | Kernel / machine | Verdict |
| --- | --- | --- | --- | --- |
| Speed: `cpufreq/scaling_cur_freq`, `cpuinfo_max_freq` | none | absent: `/sys/devices/system/cpu/cpu0/cpufreq` does not exist | 7.3.8 VM, 6.18.58.1 WSL2 | As the RFC says: a VM has none. Real files: needs hardware |
| The cores a grove may use: `cpuset.cpus.effective` | `/sys/fs/cgroup/cpuset.cpus.effective` (the root only) | root: `0-7` (VM), `0-31` (WSL2). Absent in `user.slice` and below: the user manager's `cgroup.controllers` is `cpu memory pids` | 7.3.8 VM | **RFC corrected**: the file exists only where the `cpuset` controller is enabled for the cgroup, which the default session does not do, so no grove has it unless cpuset is delegated |
| Compressed swap: `/sys/block/zram*/mm_stat` | `/sys/block/zram0/mm_stat` | `4096 80 12288 0 12288 0 0 0 0` (VM: nine fields; the first two are `orig_data_size` and `compr_data_size`). WSL2: no zram | 7.3.8 VM | Confirmed. The adapter reads the first two fields and sums over every `zram*` |
| Compressed swap: `SwapTotal`, `SwapFree` | `/proc/meminfo` | `SwapTotal: 8107004 kB`, `SwapFree: 8107004 kB` | 7.3.8 VM | Confirmed |
| Pressure: `/proc/pressure/memory` (`some avg10`) | `/proc/pressure/memory` | `some avg10=0.00 avg60=0.00 avg300=0.00 total=3` | 7.3.8 VM; 6.18.58.1 WSL2 | Confirmed on both; a line starting `some` carries `avg10=` |
| Per-grove disk: the cgroup's `io.stat`, `io` controller delegated | none below the root | the user manager's controllers are `cpu memory pids`: `io` is **not** delegated, so no cgroup of the user has `io.stat` | 7.3.8 VM | **RFC corrected**: the condition is not rare, it is the default. Per-grove disk figures are absent until `io` is delegated |
| Per-process disk: `/proc/<pid>/io` | `/proc/<pid>/io` | readable for the user's own processes, not for another user's (permission denied) | 7.3.8 VM, WSL2 | Confirmed (existing `alder-procfs` behaviour; see "Found on the way") |
| A drive's temperature: hwmon `nvme`, `drivetemp` | none | absent: `/sys/class/hwmon` is empty | VM, WSL2 | Needs hardware. The adapter takes `temp1_input` of an hwmon named `nvme` or `drivetemp`, and the drive's name from `device/block/*` or the device link |
| Processor temperature: `k10temp`, `coretemp`, `zenpower`; `x86_pkg_temp`; `acpitz` | none | absent: no hwmon device; `/sys/class/thermal` has only `cooling_device*`, no `thermal_zone*` | VM, WSL2 | Needs hardware. The VM and WSL2 rows of Observable behaviour 6 hold: no sensor, no row |
| Fans: hwmon `fan*_input` | none | absent | VM, WSL2 | Needs hardware; not read (RFC: no fan figure) |
| The draw: ACPI `power1_average` | none | absent | VM, WSL2 | Needs hardware. Read as microwatts, carried as milliwatts |
| Graphics, driver: `/sys/class/drm/card*/device/driver` | `/sys/class/drm/card1/device/driver -> .../bus/pci/drivers/virtio-pci` (VM); `card0/device/driver -> .../bus/faux/drivers/faux_driver` (WSL2, `vgem`) | the link's name is the **PCI driver of the device**: `virtio-pci` and `faux_driver` here, which are not `amdgpu`, `i915` or `xe` | VM, WSL2 | Confirmed as a way to tell the driver; neither machine has a supported one, so **no Graphics reading**, as the RFC says (acceptance test 6) |
| Graphics, name: `vendor`, `device` and `pci.ids` | `/sys/class/drm/card1/device/{vendor,device}` = `0x1af4`, `0x1050`; `/usr/share/hwdata/pci.ids` (Fedora) | `1af4:1050` is "Virtio 1.0 GPU"; `1002:150e` is "Strix [Radeon 880M / 890M]" (the file's own spelling; the RFC's "Radeon 890M" is a shortening Monitor's page must make itself); `8086:46a6` is "Alder Lake-P GT2 [Iris Xe Graphics]". Ubuntu has no `/usr/share/hwdata/pci.ids` (WSL2) | VM | Confirmed on Fedora, path `/usr/share/hwdata/pci.ids`. Absent: the name is `None` and the driver's name alone is shown |
| Graphics use, amdgpu: `gpu_busy_percent` | none | needs hardware | | Needs hardware |
| Graphics memory, amdgpu: `mem_info_vram_used`, `mem_info_vram_total`, `mem_info_gtt_*` | none | needs hardware (`mem_info_gtt_*` is not read: no figure in the RFC needs it) | | Needs hardware |
| Graphics speed, amdgpu: `pp_dpm_sclk` | none | needs hardware | | Needs hardware |
| Graphics speed, Intel: `gt_cur_freq_mhz`, `gt_max_freq_mhz` | none | needs hardware; the adapter also tries `gt/gt0/rps_cur_freq_mhz` (where `xe` and recent `i915` moved it) | | Needs hardware |
| Graphics temperature, amdgpu: `hwmon/hwmon*/temp1_input` | none | needs hardware; the adapter takes any hwmon named `amdgpu` | | Needs hardware |
| Who draws: `fdinfo` `drm-client-id`, `drm-pdev`, `drm-engine-*`, memory keys | `/proc/<pid>/fdinfo/<fd>` of a file open on `/dev/dri/*` | VM (Xwayland holding `/dev/dri/card1`): `pos`, `flags`, `mnt_id`, `ino` only. **No `drm-*` keys at all**: virtio-gpu in 7.3.8 does not write them, so such a file is not a client and no list is shown | 7.3.8 VM | Confirmed that fdinfo is readable for the user's own processes and that a driver without the keys gives no client. The keys themselves: needs hardware |
| The shared-memory note | none | needs hardware. The adapter says "shared" for `i915` and `xe`, and not for `amdgpu` | | **Unverified**: amdgpu APUs (the Strix reference class) share memory too. The RFC row is to be settled on the reference machine; until then the adapter never claims it for amdgpu |
| Charge limit: UPower `ChargeEndThreshold`; drive health: UDisks2 SMART; sign-in time: systemd D-Bus properties | not read by `alder-procfs` | These come from services through `alder-system` and `Volumes`, not from `/proc` or `/sys`; they are checked by the issues that build those ports | | Out of #751 |

## What the adapter reads on the two machines

`MachineFs` over the real `/proc` and `/sys`, two readings one second apart:

- **VM**: eight cores with use; uptime; memory and cache; swap 8 GiB free; zram `stored 4096, compressed 80`;
  memory pressure `Some(None)` (read, none); storage and the one interface `enp0s1` with rates; no speed, no
  temperature, no graphics, no power: every one of them absent, none of them zero.
- **WSL2**: 32 cores with use; swap; no zram; pressure `Some(None)`; storage (the four virtual disks, loop and
  ram devices left out); eight interfaces; no speed, temperature, graphics or power.

## Found on the way

- `alder-procfs` read an unreadable `/proc/<pid>/io` and a missing cgroup `io.stat` as zero bytes, the
  opposite of MN2 and of the RFC's row "Another user's `io` is unreadable: its disk figures are absent, not
  zero". Fixed in #808: `Usage` and `Rates` carry `read`, `written`, `net_rx` and `net_tx` as `Option`, and
  `ProcFs` and `CgroupFs` report `None` for a file that is missing or unreadable (and `None` for the
  per-process network counters, which `/proc` does not have). An empty `io.stat` is a real zero.
