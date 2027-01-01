---
rfc: "2026-12-12-alder-monitor"
title: "Alder Monitor: a grove is never a black box"
status: superseded
implementation: partial
authors: [Claude]
created: 2026-12-12
updated: 2027-01-01
issue: https://github.com/alderlinux/alder/issues/288
milestone: "Apps: Monitor"
supersedes: []
superseded_by: ["2027-01-01-settled-direction"]
blocked_on: []
---

# RFC: Alder Monitor: a grove is never a black box

**Superseded on 1 January 2027** by [The settled direction](2027-01-01-settled-direction.md). Alder Monitor is cut, with the admin helper only it used, and a borrowed system monitor takes its place ([#1573](https://github.com/alderlinux/alder/issues/1573)). The code is parked, not deleted: it moves with its history, mockups and parity points to a separate repository, and is looked at again after the first native install. The owner rates this app's design well above the borrowed monitor's; it is the likeliest to return, which is an inference and not a decision. The text below is the design it is held to if it returns; `implementation` stays `partial` until that issue moves the code.

**Accepted.** The owner approved this RFC in advance on 2026-12-12 and asked for the work to start; each open question below was settled on the drafter's recommendation, as the [decision log](#decision-log) records. The M1 skeleton is queued as the milestone's issues ([#350](https://github.com/alderlinux/alder/issues/350) to [#355](https://github.com/alderlinux/alder/issues/355)).

**As built (#350–#356, #358, #480).** The [Overview](../evidence/apps/monitor/README.md) runs in headless Sway with fixed fixtures or a window-scoped live worker (processor, memory, storage, network, app scopes and UPower battery when available). The normal launch reads identities, cgroups and limits from Groves through `groves-client` (#438); fixtures use the scripted port. Apps & groves (#356) uses the same partition and cgroup counters, with search, sorting, expansion and the named Groves handoff. Stop grove asks for confirmation; the sample changes only its scripted state, and the button is insensitive for a real grove. Per-process network figures are fixture-only. Processor (#358) adds the minute stack, figures and per-core traces, marking an effective subset only. The quota caption says “on any of them” only when the measured grove and root CPU sets match; if either is missing, it describes CPU time alone. It uses the existing Celsius display pending #1069. The [14d comparison](../evidence/apps/monitor/README.md#processor--358) used synthetic counters and a scripted cpuset. The [Monitor door](../evidence/apps/monitor/README.md#open-in-monitor--480) uses the shared arguments through the command line or GApplication’s `open` action. The file-based Open method has no matching door and rejects files. End and Force quit (#357) run through the same machine for app rows and processes: End asks the windows of the row's processes to close, through KWin's window list, and sends Terminate only where they have none (#1411); Force quit is offered ten seconds after they were asked and sent only from the alert. Where windows were asked and one is still there, the alert says: "It may be asking you something, such as whether to save: look at its window first." Where the window list cannot be read, nothing is asked or signalled. A grove, System and a grove's init offer no button on the group or process; the viewer's own processes are signalled directly and others through `alder-admind`, which the image does not install yet. Search (#1097) replaces the table with matching apps and groves, then matching processes, by name, and processes also by the folder they are in; a group result opens its place in the tree and End works from a result. Arguments and the hand-off to Files are not built (#1420, #407). No live graphics, power draw, background history or replacement test yet.

**Storage (#1092).** The page has the transfer chart, the mounted drives with used and free space, and the programs writing the most. "Mounted drives" is the volume holding the user's files and whatever is mounted under `/run/media`, `/media`, `/mnt` or `/var/mnt`. Neither Monitor nor any other app is told that a disk the system or home depends on can be ejected (#1429). The category split, drive health and the longer ranges are #1428. Monitor ejects nothing.

**Network (#1093).** The page charts one connection at a time, each from its own interface's counters, with a menu when there are several. It names the connection's kind and the Wi-Fi network; signal, link speed, address and today wait for a shared source (#1438). Apps and groves using the network are listed in samples only, per question 4.

## Summary and motivation

Monitor (`dev.alderlinux.Monitor`) is Alder's system monitor: a GTK 4 and libadwaita app in Rust that shows what the computer is doing, who is doing it, and lets a person end what is stuck. Its one idea is that **a grove is listed like an app**: with its own totals, the limits Groves set, and the real processes inside it. Tracking issue: [#288](https://github.com/alderlinux/alder/issues/288). The architecture is the [monorepo and app architecture RFC](https://github.com/alderlinux/alder/pull/299)'s; this RFC does not restate it.

The mockups (`design/mockups/14*`, eighteen images) and their parity points in [`design/milestones.md`](../../design/milestones.md) already decide what every page shows. This RFC decides what they leave open:

1. **The change to `dev.alderlinux.Groves1`** that gives Monitor each grove's cgroup and limits ([#349](https://github.com/alderlinux/alder/issues/349) builds it).
2. **Where every reading comes from**, kernel file by kernel file and service by service, and what is shown when a source is absent. Graphics, temperature and power are the ones nothing in the workspace reads yet.
3. **The claims** Monitor's own model owes, beyond PS1 to PS4 of `alder-proc`.
4. **What Monitor owns**: its bus name, its one configuration key, its persisted shapes (seven days of history), and the service that writes them.
5. **How a process the user does not own is ended.**
6. **The replacement test** Monitor passes before it enters the release image in Mission Center's place ([#360](https://github.com/alderlinux/alder/issues/360)).

An issue is not enough because 1 is a contract another app builds and installed machines keep, 4 is a file format Alder persists, and 6 gates what is in the image ([registry](README.md)).

**Outside this RFC.** How the pages look (the mockups and their points). The shared crates' existing contracts (`alder-proc`, `alder-procfs`, `alder-apps`, `alder-view`, the kit): they are used as they are on `main`, and what they must gain is listed with its issue. Anything inside a grove that the host cannot see. Services, logs and hardware inventory, which Monitor does not show (see [what Monitor is not](#what-monitor-is-not)).

## Observable behaviour

The pages are as drawn; the list below is only what a person can rely on across them.

- **Apps and groves are one list.** Chrome is one row, not forty processes. The `rust` grove is one row with its chip; opened, it shows `rustc ×8`, `rust-analyzer` and `cargo build` with their own figures, its limits ("6 of 6 cores", "5.9 of 16 GB"), Open in Groves and Stop grove (`14c`). Nothing a grove does is counted under an app or under the system as well.
- **A figure is shown only when it was read.** A laptop with no readable graphics chip has no Graphics page. A desktop has no battery figures. A sensor the kernel does not offer is absent, never "0 °C" or a dash that looks like a reading. The table under [Where each reading comes from](#where-each-reading-comes-from) says what happens for every source.
- **Ending is two steps** (`14e`): End asks the app to close; Force quit is offered only if it is still running ten seconds later, and says what it costs. The user's own processes need no password. A process that belongs to root or another user offers End only after the system has asked for an administrator's password.
- **Stopping a grove is Groves' doing.** Stop grove asks Groves to stop it, exactly as Groves' own button does. Monitor never signals a container.
- **History is local and bounded.** The hour and day ranges show what this computer recorded, for at most seven days, on this computer only. A night asleep is a hatched band, not a drop to zero (`14o`). Clear history removes all of it.
- **When Groves cannot be reached** (`14q`), one band says so; the containers' processes are still counted, in one row named "Other", with no limits; the band goes by itself when Groves answers.
- **Monitor changes nothing unasked.** It suggests a power mode and waits for a click. A Startup apps switch changes the next sign-in and stops nothing now. Monitor never ejects, formats, uninstalls or edits a grove.

**Before and after.** Before: the image has no system monitor (Mission Center and GNOME System Monitor were taken out on 12 December 2026 so that there is never a stand-in). After: Monitor is in the launcher and answers "Open in Monitor" from Groves and the launcher ([#480](https://github.com/alderlinux/alder/issues/480)).

### What Monitor is not

- Not a service manager: no list of systemd units, no start or stop of one.
- Not a log viewer, a hardware inventory or a benchmark.
- Not a way to change a grove: limits are set in Groves; Monitor shows them.
- Not a view inside other people's containers: a Podman container that is not a grove is counted (PS1) and listed under "Other", never opened.

## Claims and acceptance tests

Claims come before the design. Strength words are those of [verification](../verification.md). **PS1 to PS4** were provisional in the monorepo RFC and are final as `verification.md` states them today: they are implemented in `alder-proc` and property-tested there. This RFC adds the claims of Monitor's own model (`alder-monitor-model`, ring 1) and of the interface change. None of the new ones is written; every row is "not run" today.

### GR: a grove's cgroup and limits (`groves-core`, `groves-client`, Groves' D-Bus bridge)

| Claim | Statement | How |
| --- | --- | --- |
| GR1 `resources_cover_list` | `Resources` names exactly the groves `List` names, in the same order, each once. | Conformance suite, against the fake and the real service |
| GR2 `cgroup_means_running` | A grove has a cgroup only while its container runs: a grove whose state is `stopped`, `image-missing` or `deleting` has none. A cgroup, when present, is an absolute cgroup v2 path with no empty segment. | Conformance suite; the parser property-tested |
| GR3 `cgroup_holds_the_grove` | Every process started inside a running grove is at or below the cgroup `Resources` reports, and no process outside the grove is. | Tested in `groves-e2e` on Podman 4.9 and 5.7: start a process in a grove, read its `/proc/<pid>/cgroup` on the host. It cannot be shown against the fake, and is a named assumption there |
| GR4 `limits_are_groves_own` | The limits reported are the ones Groves' own Limits sheet shows for that grove; "no limit" is `0`, never the computer's size. | Tested against the definition in Groves' bridge; conformance suite for the encoding |
| GR5 `changes_are_announced` | Whenever a grove's cgroup or limits differ from what `Resources` last returned, `ResourcesChanged` is emitted for it with the new values. | Tested with the fake's script and in the bridge's tests |

### MN: Monitor's model (`alder-monitor-model`)

| Claim | Statement | How |
| --- | --- | --- |
| MN1 `one_headline` | For every reading there is exactly one headline: a grove at its processor limit is named; a quiet machine says everything is running smoothly. | Property-tested ([#351](https://github.com/alderlinux/alder/issues/351)) |
| MN2 `absent_is_not_zero` | A quantity whose source gave nothing produces no figure, no chart point and no row that reads as zero; a page whose defining source is absent is not in the sidebar. | Property-tested: for every reading with any subset of sources absent, the view holds no value for them |
| MN3 `limit_only_from_groves` | A limit is shown for a grove only if `Resources` reported it for that name; with Groves unreachable no limit is shown. Use against a memory limit is the cgroup's `memory.current`, the figure the kernel compares with the limit, never a sum of processes. | Property-tested |
| MN4 `groves_down_counts_all` | With Groves unreachable, every process is still in exactly one group; processes in a container's cgroup are in the one group "Other"; the groups still sum to the whole (PS1 carried through `14q`). | Property-tested |
| MN5 `end_route_is_by_owner` | End for a process the user owns produces a command for the unprivileged signal port; for any other owner it produces a command for the privileged port, and nothing for the unprivileged one. The ten-second gate and the permit (PS3) apply to both. | Property-tested |
| MN6 `mode_needs_a_click` | The command that changes the power mode is produced only by the event of the person choosing it. | By construction (one arm of `step`), with a property test over generated event sequences |
| MN7 `history_reads_anything` | `history::read` is total over arbitrary bytes: it returns the samples it understands, skips a line it does not, ignores a column it does not know, and returns `Newer` for a shape version above its own. It never panics, and nothing it returns causes a file to be deleted or rewritten. | Property-tested and fuzzed |
| MN8 `asleep_is_a_gap` | A span during which the computer was suspended is one `Asleep` span in the series. No sample is invented inside it and none reads as zero. A span with no sample for another reason is `NoReading`, a different value. | Property-tested |
| MN9 `history_is_bounded` | After `prune(now)`, no file older than seven days remains in the plan's kept set, and no file newer than that is in its removed set. | Property-tested |
| MN10 `estimates_never_exceed` | The power attributed to apps and groves sums to no more than the measured draw, and is produced only when a draw was measured. | Property-tested |

### Acceptance tests

In the development VM unless a reference machine is named ([polish programme](2026-12-10-polish-programme.md)).

1. Start a build in a grove limited to six cores. Monitor's headline names the grove; the grove is one row; opened, it lists the compiler's processes; the sum of every row's processor share equals the Processor page's "in use" within one sample.
2. Stop Groves' service and keep the build running. The band of `14q` appears, the build's processes are in "Other", no limit is shown. Start Groves: the band goes and the grove is back, with no restart of Monitor.
3. Change the grove's memory limit in Groves. Monitor shows the new limit within two seconds, without a restart.
4. End an app that ignores the request. After ten seconds, and not before, Force quit is offered; choosing it ends the app. Run a program that reuses the PID: it receives nothing (PS2).
5. End a root-owned process: the system's password dialog appears first; cancelling it sends nothing.
6. On a machine with no battery, no Graphics source and no temperature sensor (the VM): no Graphics page, no battery figures, no temperature row; no figure anywhere reads zero for them.
7. Suspend for ten minutes with the day range open: the gap is the hatched band. Sign out and in: the history is still there. Boot the previous image (A → B → A, [#252](https://github.com/alderlinux/alder/issues/252)): Monitor on the older image starts, and shows either the history or none, and never an error.
8. With Monitor's window closed for an hour, the sampler's processor use and memory are within the budget below, measured on both reference machines.

## Design and boundaries

### Crates

| Crate | Ring: tier, layer | What it does for Monitor |
| --- | --- | --- |
| `alder-monitor-model` (`apps/monitor/model`) | 1: core, model | Every decision above: grouping for display, the headline, what is absent, the pages' view values, the history shape (`read`, `prune`, the span types), the End routing, the configuration area. No toolkit, no clock, no files. |
| `alder-monitor` (`apps/monitor/app`) | 4: edge, app | The window, the worker that samples off the main thread, the windowless sampler, and the wiring of adapters to the model. Holds no decision. |
| `alder-proc` | 1: core, model | As on `main`: snapshots, `attribute`, rates, series, the End machine, the ports `Procs`, `Cgroups`, `Signals`. Gains the `Machine` port, additively ([#750](https://github.com/alderlinux/alder/issues/750)). |
| `alder-procfs` | 2: edge, adapter | The kernel's text files: `/proc` and cgroup v2 today; gains `/sys` for the `Machine` port ([#751](https://github.com/alderlinux/alder/issues/751)). |
| `alder-system` | 2: edge, adapter | The system's D-Bus services, as today: UPower (battery), power-profiles-daemon (the mode), NetworkManager (the connection). Monitor reads; it does not change this crate's shape. |
| `groves-core`, `groves-client` | 1 and 2 | The Groves port, its fake and its client. Gain `GroveResources` ([#349](https://github.com/alderlinux/alder/issues/349)). |
| `alder-apps`, `alder-apps-gio` | 1 and 2 | App names and icons, startup apps, and every "Open in …" (the `Launcher`). Monitor holds no launch code. |
| `alder-fileops`, `alder-fileops-gio` | 1 and 2 | The `Volumes` port for the Storage page's drives. |
| `alder-config`, `alder-log`, `alder-command`, `alder-view`, `alder-ui` | | Configuration, logging (`tracing` to the journal), the palette and keys, the view vocabulary and the widgets, as every app uses them. |

The rule for which adapter reads what: **a file the kernel writes is `alder-procfs`'s; a D-Bus service is `alder-system`'s.** Monitor's binary opens neither a file under `/proc` or `/sys` nor a bus connection of its own.

Monitor starts no process: it is not under `[spawn]` in `rings.toml` and does not ask to be. It never talks to Podman.

### The change to `dev.alderlinux.Groves1`

Today `List` returns `(name, image, state, updates, is_default)`. Monitor needs, for each grove, the cgroup its container runs in (to attribute processes, PS1) and the limits Groves set (to show use against them). Version 1 of the interface allows new methods, signals and properties and nothing else, so `List`'s signature does not change. The addition is **one method and one signal**, and the `Version` property becomes **3**.

```xml
<!--
  Since version 3. For Monitor: where each grove's container runs, and the limits it runs under.
  One row for each grove List returns, in List's order: (name, cgroup, cpu_limit, memory_limit).

    name          the grove's name, as in List
    cgroup        the cgroup v2 path of the grove's container, relative to the cgroup mount
                  and starting with "/", for example
                  /user.slice/user-1000.slice/user@1000.service/user.slice/libpod-<id>.scope
                  It is the path Podman reports for the container. Every process of the grove
                  is at or below it and no other process is (conmon is not below it).
                  "" when the grove has no running container.
    cpu_limit     the processor limit in thousandths of a core (6000 is six cores),
                  or 0 for no limit
    memory_limit  the memory limit in bytes, or 0 for no limit

  The limits are the ones Groves' own Limits sheet shows: the definition's for a grove Groves
  made, and what Podman reports for an adopted box. They are never the computer's own size.

  Before Groves has reached Podman the answer is not known, and the call fails with
  dev.alderlinux.Groves1.Error.NotReady, not with an empty list.
-->
<method name="Resources">
  <arg name="groves" type="a(ssut)" direction="out"/>
</method>

<!--
  Since version 3. A grove's cgroup or limits are no longer what Resources last returned:
  its container started or stopped, was made again, or its limits were changed. The
  arguments are the grove's new row. A grove that is gone is announced by GroveRemoved only.
-->
<signal name="ResourcesChanged">
  <arg name="name" type="s"/>
  <arg name="cgroup" type="s"/>
  <arg name="cpu_limit" type="u"/>
  <arg name="memory_limit" type="t"/>
</signal>
```

**The port** (`groves-core::port`), additive: nothing existing changes shape, so code written against the port today compiles unchanged. It follows the precedent of `GroveRecords`, a separate trait for a separate caller.

```rust
/// A cgroup v2 path as Groves reports it: absolute, no empty segment, no NUL.
pub struct ContainerCgroup(String);          // ContainerCgroup::parse(&str) -> Result<Self, PortError::Malformed>

/// A processor limit in thousandths of a core. Never zero: no limit is `None`.
pub struct MilliCores(NonZeroU32);

/// One row of `Resources`.
pub struct Resources {
    pub name: GroveName,
    pub cgroup: Option<ContainerCgroup>,     // None: no running container
    pub cpu_limit: Option<MilliCores>,       // None: no limit
    pub memory_limit: Option<NonZeroU64>,    // bytes; None: no limit
}

/// What Monitor asks of Groves.
pub trait GroveResources {
    /// One row for each grove `Groves::list` returns, in its order.
    fn resources(&self) -> Result<Vec<Resources>, PortError>;
    /// Calls `on_change` with a grove's new row until the returned value is dropped.
    fn watch_resources(&self, on_change: Box<dyn Fn(&Resources)>) -> Subscription;
}
```

- `groves-core` does not depend on `alder-proc`: Monitor's binary turns a `ContainerCgroup` into an `alder_proc::CgroupPath` (both parse the same text) and a `GroveName` into a `GroveKey`.
- `FakeGroves` implements the trait from scripted rows, with `set_resources(name, …)` announcing the change. The conformance suite gains GR1, GR2, the encoding half of GR4, and GR5.
- `groves-client` implements it; `NotReady` is "starting" as it already is for `Definitions`, and a service whose `Version` is below 3 answers `PortError::Unavailable`, so an older Groves reads as "Groves cannot be reached", which is the state `14q` already draws.
- The test that compares `groves-client` with the XML covers the new method and signal, as it does the others.
- Groves' bridge takes the cgroup from the container's inspection (`State.CgroupPath` in libpod's inspect answer), which its engine already performs when a grove starts.

**What Monitor does with it.** At start, and on every `GroveChanged`, `GroveRemoved` and `ResourcesChanged`, Monitor holds the current rows. Groves exits thirty seconds after its last window and job; nothing can change a grove while it is not running, except a container started by hand. So when a sample shows a process in a container's cgroup that no known row covers, Monitor calls `Resources` again (which starts Groves), at most once in ten seconds. If Groves does not answer, that is the state of `14q`.

**"Other".** With no rows, Monitor still has to tell a container's processes from an app's. It recognises a container by the cgroup's name: a segment matching `libpod-<64 hexadecimal digits>.scope` under the systemd cgroup manager, or `<64 hexadecimal digits>` alone under the cgroupfs manager. **Corrected in #349, from Podman 5.7 on a real machine:** the systemd manager names it `libpod-<id>.scope` (conmon is in its own `libpod-conmon-<id>.scope`), but the cgroupfs manager names it by the bare id, with no `libpod-` prefix, so the first text of this paragraph (`libpod-<id>` under both) was wrong. A grove made by Distrobox can have a `container` child below its scope (#672); processes are at the scope or below it. A container that is not a grove (someone's `podman run`) is in "Other" whether Groves is reachable or not.

**Which figure is a grove's total.** A grove's processor, memory and disk totals come from its cgroup (`cpu.stat`, `memory.current`, `io.stat`), because that is what its limit applies to and because memory there counts shared pages once. Its process rows come from `/proc`. An app's totals come from its systemd scope's cgroup in the same way. PS1 is stated over processes and holds for the rows; the cgroup figure is what the group's own line shows. Where the two differ (page cache, shared pages), the group's line is the larger and is the true one for "how close is this grove to its limit".

### Where each reading comes from

"Absent" means the file does not exist, cannot be read without privilege, or the service does not answer. The rule is MN2: an absent source gives no figure. Sources marked † were not probed for this RFC; they are from the drafter's memory of the kernel's documentation, and [#751](https://github.com/alderlinux/alder/issues/751) checks each on both reference machines and in the VM before relying on it.

**Processor, memory, storage and network**

| Reading | Source | When it is absent |
| --- | --- | --- |
| Use, whole and per core | `/proc/stat` (`cpu`, `cpuN` lines) | Cannot be on Linux; the page shows the failed state |
| Speed | `/sys/devices/system/cpu/cpu*/cpufreq/scaling_cur_freq`, `cpuinfo_max_freq` † | No Speed figure (a VM has none) |
| Processes, threads, owner | `/proc/<pid>/stat`, `status` (`Threads`, `Uid`), `cmdline`, `cgroup`, `io` | Another user's `io` is unreadable: its disk figures are absent, not zero |
| Uptime | `/proc/uptime` | No figure |
| The cores a grove may use | `cpuset.cpus.effective` in the grove's cgroup, **only where the `cpuset` controller is enabled for it**: the default session enables `cpu`, `memory` and `pids` only, so below the root the file does not exist ([evidence](../evidence/apps/monitor/sources.md)) | See [question 3](#unresolved-questions): cores are marked only when this is narrower than the machine |
| Memory in use, available, cache | `/proc/meminfo` (`MemTotal`, `MemAvailable`, `Cached`, `SReclaimable`) | Cannot be on Linux |
| Compressed swap | `/sys/block/zram*/mm_stat` (probed: the first two fields are the stored and the compressed size) and `SwapTotal`, `SwapFree` | No Compressed swap figure |
| Pressure | `/proc/pressure/memory` (`some avg10`, probed) | The figure says "None" only when the file was read and reports none; with no file there is no figure |
| Reads and writes, whole machine | `/proc/diskstats` | No chart |
| Reads and writes, per process and per grove | `/proc/<pid>/io`; the cgroup's `io.stat` | Absent where the `io` controller is not delegated to the user, **which is the default session** (the user manager has `cpu memory pids`, [evidence](../evidence/apps/monitor/sources.md)): per-grove disk figures are absent until it is delegated |
| Drives, their size, free space, model, removable | The `Volumes` port (`alder-fileops-gio`: GIO, UDisks2) | The drive is not listed |
| A drive's health | UDisks2's SMART properties, through `Volumes` † | No health word. Monitor never runs a SMART test |
| A drive's temperature | hwmon: `nvme` (`temp1_input`), `drivetemp` for SATA † | No temperature |
| What fills a drive (Apps, Groves, Your files, System) | Sizes of `~/Groves`, Flatpak's directories and Home, walked by `alder-fileops` off the main thread and cached | The bar shows used and free only until the walk finishes; never a guess |
| Network down and up, whole machine | `/proc/net/dev`, per interface | No chart |
| Connection, signal, link speed, address | NetworkManager, through `alder-system` | The figures the service did not give are absent |
| Network **per app and per grove** | **No source without privilege.** `/proc` has no per-process counters, cgroup v2 has no network controller, and a grove shares the host's network namespace | See [question 4](#unresolved-questions): the column and the "Using the network" list are not shown |

**Graphics**

One row per driver, because the kernel has no common interface beyond DRM's per-client `fdinfo`.

| Reading | `amdgpu` | Intel (`i915`, `xe`) | NVIDIA's proprietary driver | Any other, or none |
| --- | --- | --- | --- | --- |
| That a GPU exists, and its driver | `/sys/class/drm/card*/device/driver` (the link's name) and `vendor`, `device` | the same | the same (`nvidia`) | The page is not in the sidebar unless use can be read |
| Its name ("Radeon 890M") | `vendor` and `device` looked up in `hwdata`'s `pci.ids` (`/usr/share/hwdata/pci.ids`, probed: the file spells it "Strix [Radeon 880M / 890M]", so the page shortens it) | the same | the same | The driver's name alone |
| Use | `device/gpu_busy_percent` † | The sum of every client's `drm-engine-*` time from `/proc/<pid>/fdinfo/<fd>` between two samples † | NVML (`libnvidia-ml.so`, opened at run time when present) | No Graphics page |
| Video memory | `device/mem_info_vram_used`, `mem_info_vram_total`, and `mem_info_gtt_*` † | The clients' `drm-total-*` and `drm-resident-*` keys of `fdinfo` †; there is no total | NVML | No Memory figure and no dashed line |
| Speed | `device/pp_dpm_sclk` (the starred line) † | `gt_cur_freq_mhz`, `gt_max_freq_mhz` under the card (`i915`) † | NVML | No Speed figure |
| Temperature | `device/hwmon/hwmon*/temp1_input` † | None the driver offers on integrated graphics | NVML | No Temperature figure |
| Who draws ("Using the graphics") | `fdinfo`: `drm-client-id`, `drm-pdev`, `drm-engine-*`, counted once per client | the same | NVML's per-process list | No list |
| The shared-memory note | Shown when the adapter reports the memory as shared with the system †; not settled for an `amdgpu` APU, so not shown for `amdgpu` until a reference machine says | Shown for integrated graphics | Not shown | Not shown |

`fdinfo` of the user's own processes is readable without privilege; another user's is not, and such a client is simply not listed. On a machine with two GPUs the page shows the one the session draws with (the card KWin's process holds open), and the second is not drawn yet ([question 6](#unresolved-questions)).

**Temperature**

| Reading | Source, first that exists | When none exists |
| --- | --- | --- |
| Processor | hwmon by `name`: `k10temp` (`temp1_input`), `coretemp` (the input whose label is the package), `zenpower`; then `/sys/class/thermal/thermal_zone*` whose `type` is `x86_pkg_temp`; then `acpitz` † | No Temperature figure on the Processor page and no temperature row in "This laptop" |
| Graphics | As the Graphics table | No figure |
| Drive | As the storage table | No figure |
| Fans | hwmon `fan*_input` † | Not drawn; Monitor shows no fan figure in this RFC |

A sensor is read as millidegrees Celsius and carried as such; the unit shown follows the desk's region through `alder_domain::quantity`. A value outside −40 to 150 °C is treated as absent: a broken sensor is not a reading.

**Power**

| Reading | Source | When it is absent |
| --- | --- | --- |
| Battery level, state, time left | UPower's display device, through `alder-system` | A computer with no battery has no battery figures (`14j`) |
| Health | UPower `Capacity` (full charge against design) | No Health figure |
| Charge limit | UPower `ChargeEndThreshold`, where the firmware has one † | No Charge limit figure. Monitor shows the limit, not a schedule: "after Tuesday" in `14j` has no source and is not shown |
| The draw, in watts | On battery: UPower `EnergyRate`. Plugged in, or with no battery: an ACPI power meter in hwmon (`power1_average`) where the machine has one † | No chart and no draw figure. See [question 5](#unresolved-questions): if no draw can ever be read on this machine, the Power page is not in the sidebar |
| Power mode, and changing it | power-profiles-daemon, through `alder-system` (`profile`, `profiles_offered`, `set_profile`), the same calls quick settings makes | No Power mode figure and no suggestion |
| Who uses the most power | An estimate: the measured draw shared out by processor time and graphics time over the range (MN10). The list says it is an estimate | No list without a measured draw |

RAPL (`/sys/class/powercap/*/energy_uj`) would give the processor's draw on a plugged-in machine, but the kernel makes it readable by root only, as a defence against a side channel. Monitor does not read it and has no helper that does.

**Startup apps** (`14k`). The Apps group is `alder-apps`' `Apps::startup` and `set_startup` (the XDG autostart entries, which are already plain text in `~/.config/autostart`); Settings' own list ([#420](https://github.com/alderlinux/alder/issues/420)) is the same port, so the two never disagree. Impact is measured, not declared: the processor time and peak memory of the app's scope in its first minute after sign-in, recorded by the sampler, and "None" for an app that is switched off. The sign-in time is the user manager's time to reach `graphical-session.target`, read from systemd's D-Bus properties through `alder-system` †; the time "without" an item is an estimate and is worded as one. The Groves group needs something Groves does not have ([question 7](#unresolved-questions)).

### Ending a process the user does not own

Owner decision of 12 December 2026 (`design/milestones.md`): ending a process that runs as root asks for authorisation. `alder-procfs` sends signals as the user and cannot do it; Monitor may not start `pkexec` (only `[spawn]` crates start a process, and Monitor is not one).

The route is Alder's privileged helper, a small D-Bus service on the system bus that the [Editor RFC](2026-12-12-alder-editor.md#the-helper-devalderlinuxadmin1) defines for saving a system file (`dev.alderlinux.Admin1`, built by [#763](https://github.com/alderlinux/alder/issues/763)). It is the second user that [shared capabilities](../shared-capabilities.md) said would make authorisation a shared stack. What Monitor needs from it is one method: send `SIGTERM` or `SIGKILL` to a process named by PID **and start time** (so PS2 holds across the boundary: the helper reads the start time again before it signals), guarded by its own polkit action, whose prompt names the process. Its client implements `alder_proc::Signals`, so the End machine, the ten-second gate and the permit are the same code for both routes; MN5 decides which port a command goes to, from the owner's user id.

Until the helper exists, a row the user does not own offers no End. That is the absent rule again: an action Monitor cannot carry out is not offered.

### What Monitor owns

| Interface | Shape |
| --- | --- |
| Application id and bus name | `dev.alderlinux.Monitor`, on the session bus, in `rings.toml` under `[bus]` (owner: `alder-monitor`). Single instance, D-Bus activatable. It exposes GApplication's own interface and no other: the door ([#480](https://github.com/alderlinux/alder/issues/480)) is the application's `open`, parsed by `alder_apps::door`. |
| Configuration | `~/.config/alder/apps/monitor.toml`, declared in `alder-monitor-model` with `alder-config` ([configuration RFC](2026-12-12-config-in-dotfiles.md)). One key: `[history] keep = true`. Set to `false`, nothing is recorded and what was recorded is removed. Seven days is the owner's decision and is not a key. Key overrides sit under `[keys]` in the same file, in `alder-command`'s keymap shape. There is no GSettings schema. |
| State | `~/.local/state/alder/monitor/state.toml`: the window's size, the chosen range, the sorted column and the By app / All processes switch. Read tolerantly; a file that does not parse is ignored and replaced at the next change. |
| History | `~/.local/state/alder/monitor/history/`, below. |
| Commands | The generated table `/usr/share/alder/commands/dev.alderlinux.Monitor.json`, as for every app. |
| In the image | `/usr/bin/alder-monitor`; the desktop entry, icon, D-Bus service file and command table under `/usr/share`; a systemd user unit that starts the sampler with the session. Nothing in `/etc` or `/var`. |

### History and the sampler

The minute range needs nothing kept: the window samples once a second while it is open. The hour and day ranges show a time before the window was opened (`14n`: "the build starting at 07:55"), so something must have been sampling. By the monorepo RFC's test (state that must outlive a window, with one writer), that is a service: **Monitor itself, running without a window.** The same binary is started with the session by its user unit (`alder-monitor --gapplication-service`), holds the sampler, and opening Monitor shows a window in that process. There is one writer of the history by construction, and Clear history is a call within one process.

- **What it samples.** Every 15 seconds: the machine's totals (processor, memory, graphics use where there is a source, disk and network rates, the draw) and each group's processor and memory (each grove by name; Apps and System as two sums). It keeps the last hour of these in memory, which is the hour range.
- **What it writes.** Every five minutes, one line: the mean and the peak of the twenty samples. One text file per day, `YYYY-MM-DD.tsv`: a first line `alder-monitor-history 1` and a line of column names, then tab-separated lines that begin with the wall-clock time and the monotonic time. A day is 288 lines; seven days are kept and older files are removed (MN9). Written by append and `fsync`; a torn last line is a line `read` skips (MN7).
- **Asleep.** Each line carries both clocks. Wall-clock time that passed while the monotonic clock did not is a suspension: an `Asleep` span (MN8). Time missing from both (the sampler was not running, the computer was off) is `NoReading`. `14o` draws the first; the second is drawn before the day range is built.
- **Rollback (R8).** The shape's version is in each file's first line. An older Monitor that meets a higher version returns `Newer`, shows no history for that day, and leaves the file alone. A column it does not know is ignored by name. So A → B → A neither breaks the older Monitor nor loses the newer one's history.
- **Privacy.** The files hold totals and grove names: no command lines, no file names, no window titles. Nothing sends them anywhere. They are in Home, so a Home backup copies them like any other file there.
- **Budget (a proposal, not measured).** With no window: under 0.1% of one core averaged over an hour, under 15 MB resident, and no wake-up more often than every 15 seconds. It is measured on both reference machines before the unit is enabled in the image ([#360](https://github.com/alderlinux/alder/issues/360)). If the walk over `/proc` does not fit, the sampler keeps machine totals and cgroup totals only (a few files per grove) and leaves processes to the window.

### Logging and errors

`alder_log::init("dev.alderlinux.Monitor")` in the binary; the model returns typed values and does not log. A source that fails once is logged once at `warn` with the path, and not again until it has succeeded and failed again: a sensor that vanished must not write to the journal every second.

## Compatibility and reversibility

- **Groves1.** The change is additive within version 1. A caller that knows version 2 notices nothing. A Monitor that meets a Groves below version 3 (an older image's Groves cannot occur, since both ship in one image; a Groves started from a development build can) shows `14q`.
- **An installed machine** gains an app, one user unit and, once used, files under `~/.local/state/alder/monitor/` and perhaps `~/.config/alder/apps/monitor.toml`. Rolling back to an image without Monitor leaves those files unread; rolling forward again finds them.
- **Undoing it.** Removing Monitor removes one row of the image's app list and the unit. `Resources` would stay in Groves1, as every interface addition does; that is the only part that cannot be taken back, and it is why it carries no Monitor-specific word.
- **The history shape** is a public format from the first release that writes it. Its version line is what lets it change.

## Alternatives

| Alternative | Verdict |
| --- | --- |
| Keep Mission Center | It lists a grove's processes among everyone's and cannot name the grove or its limits, which is the point of #288. It also cannot wear Alder's language. Taken out of the image on 12 December 2026 with the other stand-ins. |
| Extend `List` to carry the cgroup and limits | Not allowed within Groves1: a changed signature is `Groves2`, and every client breaks for two fields one client wants. |
| Monitor reads the cgroup from Podman's socket itself | Only Groves talks to Podman (R7). It would also make Monitor a second reader of the engine's state, with its own idea of which containers are groves. |
| Monitor finds groves by cgroup name alone, and reads limits from `cpu.max` and `memory.max` | No name, no chip, and the wrong limit: Groves writes "no processor limit" as a quota of every core ([#672](https://github.com/alderlinux/alder/issues/672)), which read back from the kernel is "12 cores". It is kept only as the fallback that makes "Other" possible. |
| Whole cores on the wire, as the definition has them | Simpler today, and wrong for an adopted box made with a fractional limit. An interface is additions-only, so the unit that can say both is chosen once. |
| `sysinfo`, `procfs` or another crate in place of `alder-procfs` | `alder-procfs` exists, is behind ports with a conformance suite, and reads only what the views show. A general crate reads more than is shown and decides for itself what a missing file means. |
| `nvidia-smi`, `sensors`, `upower` as commands | Monitor may not start a process, and their text output is not a contract. |
| RAPL or eBPF through a privileged helper, for power and per-app network | Each widens what an unprivileged app can learn about the machine and other users. Not for a default app without its own RFC. |
| History only while the window is open | No service to run, and the hour and day ranges would be empty exactly when a person opens Monitor to ask "what happened". The mockups draw history that predates the window. |
| A separate sampler binary | A second crate and a second writer to coordinate with for Clear history. The app without a window is the pattern Groves already uses. |
| History in SQLite | A dependency with C in it and a file an older reader cannot skim. A day of readings is 288 short lines. |

What would change these: per-app network becoming something people ask for (then the BPF helper's RFC); a third reader of cgroups appearing (then "which containers exist" moves into a shared crate); the sampler missing its budget.

## Evidence and rollout

**Read for this RFC, 12 December 2026, in this repository:** the Groves1 XML, `groves-core`'s port, fake, conformance suite, definition and limits modules, `groves-client`, Groves' D-Bus bridge; `alder-proc` and `alder-procfs` whole; `alder-system`'s public functions; `rings.toml`; the parity points of all eighteen Monitor images in `design/milestones.md`, and the mockup sources for Graphics, Power and Startup apps (`monitor2.js`); the monorepo, configuration and home-backup RFCs; `docs/shared-capabilities.md` and `docs/verification.md`; the milestone's issues and the image's app checks.

**Not verified, and where each is checked:**

- That Podman's inspect answer carries the container's cgroup as `State.CgroupPath`, relative to the mount, and that every process of a grove is below it, conmon not: **verified** on Podman 5.7 with both managers by hand and by the GR3 test (`gr3_a_groves_processes_are_at_or_below_the_cgroup_resources_reports`), which `groves-e2e` also runs on 4.9 ([#349](https://github.com/alderlinux/alder/issues/349)). A grove shares the host's process namespace (Distrobox starts it with `--pid host`), so `podman top` lists every process of the computer: only the cgroup attributes a process to a grove.
- Podman's `libpod-<id>.scope` naming: **under the systemd manager only**; under cgroupfs it is the bare id (corrected above).
- Every source marked † above: [#751](https://github.com/alderlinux/alder/issues/751), on both reference machines and in the VM, recorded under `docs/evidence/`.
- NVML's presence and licence terms for loading it at run time: before the NVIDIA step.
- The sampler's cost: before the unit is enabled.
- Mission Center's feature list, used for the replacement test: from the drafter's memory of its 1.x releases. The first step of running the test is to walk Mission Center in the VM and correct the list.

Nothing in this RFC has been run.

**Steps.** Each is safe alone.

1. M1, as queued: [#350](https://github.com/alderlinux/alder/issues/350) to [#355](https://github.com/alderlinux/alder/issues/355), against the fakes.
2. [#349](https://github.com/alderlinux/alder/issues/349): `Resources` in Groves1, the port, the fake, the client and the conformance suite. Then [#438](https://github.com/alderlinux/alder/issues/438): real groves in Monitor, checked in the VM.
3. [#750](https://github.com/alderlinux/alder/issues/750): the `Machine` port and its fake in `alder-proc`, with the process owner and thread count. Then [#751](https://github.com/alderlinux/alder/issues/751): its real side in `alder-procfs`, for `amdgpu` and Intel first.
4. M2 as queued: [#356](https://github.com/alderlinux/alder/issues/356), [#357](https://github.com/alderlinux/alder/issues/357), [#358](https://github.com/alderlinux/alder/issues/358), [#480](https://github.com/alderlinux/alder/issues/480).
5. The pages drawn in #359 and not yet queued: Memory, Graphics, Storage, Network, Power, Startup apps, search, All processes, the hour and day ranges with the sampler and the history, the loading and failed states. Each becomes an issue in the milestone against the contracts of step 3; they are not filed by this RFC.
6. Ending a process the user does not own, once the helper of the Editor RFC exists ([#763](https://github.com/alderlinux/alder/issues/763)).
7. NVIDIA through NVML, as its own change with its `deny.toml` review.
8. [#360](https://github.com/alderlinux/alder/issues/360): the replacement test below, the sampler's budget, the image.

**Finish line.** The acceptance tests pass in the VM and the replacement test is recorded.

### The replacement test

Monitor enters the release image when every row passes, in the development VM and on both reference machines, with the result of each row recorded under `docs/evidence/apps/monitor/replacement.md`. Until then it ships in development images only. Mission Center is no longer in the image (owner, 12 December 2026: no stand-ins), so it is installed from Flathub beside Monitor for the comparison and removed afterwards; the two are never both in a release image.

The rows are the things a person opens Mission Center to do. "As well" means the same answer in no more steps.

| # | A person wants to | Passes when |
| --- | --- | --- |
| 1 | See why the computer is slow | Within two seconds of opening, the app or grove using the most processor is the first row of "Using the most", and the headline names it if it is at a limit. Mission Center's top process belongs to that row. |
| 2 | See what is using the memory | The Memory page's "in use" agrees with Mission Center's within 2%, and the biggest user is the same app. |
| 3 | Close an app that has stopped responding | End, then Force quit after ten seconds, ends a program that ignores `SIGTERM`. No password for the user's own app. |
| 4 | Find one process by name and end it | Typing its name in search finds it; End works from the result. |
| 5 | See each core | The Processor page shows every core of the machine, and each agrees with Mission Center's within one sample. |
| 6 | See what the graphics chip is doing | On the AMD and the Intel reference machine, use and memory are shown and agree with Mission Center's within five points. On a machine Monitor cannot read, the page is absent and no figure is wrong. NVIDIA is recorded as passing or as waiting for step 7; it does not block a release for machines without it. |
| 7 | See disk activity and free space | Writing a 1 GB file shows on the Storage chart while it happens; each drive's free space agrees with Files'. |
| 8 | See network speed | A download shows on the Network chart at the rate the downloading program reports, within 10%. |
| 9 | See how hot the computer is and how the battery is doing | On both reference laptops: a processor temperature within 3 °C of `sensors`, the battery level equal to the taskbar's. |
| 10 | See what a container is doing | The thing Mission Center cannot do: a build in a grove is one row with the grove's name, its processes under it and its limit beside it. With Groves stopped, the processes are still counted (`14q`). |
| 11 | Leave it open without paying for it | Monitor's own processor use with the Overview open is no more than Mission Center's with its Performance page open, measured over five minutes on each reference machine; the sampler meets its budget with the window closed. |
| 12 | Use it without a mouse, and with a screen reader | Every action in rows 1 to 10 has a keyboard path listed in the palette, and every figure has an accessible name that includes its unit. |

Not in the test, on purpose, because Monitor does not do them and this RFC says so: Mission Center's Services page, its fan speeds, and its hardware details (memory slots, the motherboard). A person who needs them has `systemctl` and `sensors` in a grove or in Terminal.

## Unresolved questions

Each had a recommendation; each was accepted on 2026-12-12 (see the decision log). They are kept here as the record of what was open.

1. **The shape of the interface change.** *Decided: one method `Resources` and one signal `ResourcesChanged`, version 3, as above; a separate port trait, so nothing existing changes.*
2. **The unit of the processor limit.** *Decided: thousandths of a core, 0 for none.*
3. **Marking "the grove's six cores" (`14d`).** Groves limits a grove by quota: six cores' worth of time on any core, not six particular cores. *Decided: Monitor marks cores only when the grove's cgroup has a `cpuset` narrower than the machine. With a quota alone no core is marked and the line below says "rust may use the time of 6 cores, on any of them". The fixture `processor-building` stays as drawn. Whether Groves should pin a grove to cores is Groves' question and is not asked here.*
4. **Network per app and per grove (`14c`'s Network column, `14i`'s "Using the network").** There is no source without privilege. *Decided: not shown. The column is absent on a live machine and the list is not drawn; fixtures keep the mockup's figures. A privileged accounting helper would be its own RFC.*
5. **The draw on a machine that cannot report one.** *Decided: no chart and no draw figure while plugged in without a power meter; on a machine with neither a battery nor a meter, the Power page is not in the sidebar, as Graphics is not on a machine with no readable GPU. This narrows `14j`'s last point ("with no battery the page is Power with the draw only") to machines that have a meter.*
6. **Two GPUs.** *Decided: the page shows the one the session draws with; a second GPU is drawn before it is built.*
7. **Groves in Startup apps (`14k`).** Groves has no "starts with the session" option, and Groves1 does not carry one. *Decided: the Apps group ships; the Groves group waits for that option to exist in Groves, which is a feature for the owner to schedule ([#752](https://github.com/alderlinux/alder/issues/752)).*
8. **History while the window is closed.** *Decided: yes, by Monitor running without a window from sign-in, with `[history] keep` to turn it off, subject to the budget being met on reference hardware.*
9. **The history's format.** *Decided: one tab-separated text file per day with a version line, five-minute lines, seven days.*
10. **Ending another user's process.** *Decided: through the privileged helper of the Editor RFC, one method, PID and start time; no End is offered until it exists.*
11. **NVIDIA.** *Decided: NVML loaded at run time, as a later step with its own dependency review; `amdgpu` and Intel first.*
12. **Services, fans and hardware details**, which Mission Center has. *Decided: not in Monitor, and not in the replacement test.*
13. **"After Tuesday" beside the charge limit (`14j`).** *Decided: not shown; no source schedules a charge limit.*

## Decision log

2026-12-11: Owner (direction, in the monorepo RFC's log): Alder owns Monitor; a grove is never a black box ([#288](https://github.com/alderlinux/alder/issues/288)). The M1 skeleton does not wait for this RFC; shipping in the image does.

2026-12-12: Owner, recorded in `design/milestones.md` with the images of #359: seven days of local history with Clear history; with Groves down, container processes are one "Other" row under a red band; Power suggests a mode and never switches without a click; ending a process that runs as root asks for authorisation; Graphics and Power are drawn dark only. And, the same day: one dark theme; no stand-in apps in the image; configuration is plain text; names are `dev.alderlinux.*`; logging is `tracing` to the journal; only `[spawn]` crates start a process; only Groves talks to Podman.

2026-12-12: Owner: approved this RFC in advance and asked for work on it to start, as relayed by the coordinating agent to the drafter. Status is `accepted` on that basis. The thirteen questions above each carried the drafter's recommendation; the owner accepted each on 2026-12-12 on the coordinator's recommendation, without reading them one by one. Three of them narrow what an accepted mockup shows on a live machine (3, the marked cores; 4, per-app network; 5, the draw on a machine with no meter) and one drops a detail (13); they are listed in the drafter's report to the owner so that they can be reversed.

2026-12-12: The interface change of [#349](https://github.com/alderlinux/alder/issues/349) is the one stated under [The change to `dev.alderlinux.Groves1`](#the-change-to-devalderlinuxgroves1).

2026-12-31: Marked superseded by the [ownership ladder RFC](2026-12-31-ownership-ladder-and-app-decommissioning.md).

2027-01-01: That RFC was withdrawn. This one is superseded by [The settled direction](2027-01-01-settled-direction.md) instead: alder Monitor is cut, with the admin helper only it used, and a borrowed system monitor takes its place.
