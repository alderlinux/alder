# Monitor Overview, Apps & groves and Processor

## Fixed samples · #352, #353, #355, #356 and #358

These GTK windows use **sample data**, not a live machine or an Alder session. Even `--fixture empty` runs without a worker. See [the source probes](sources.md) for the separate question of which counters can be read.

| Fixture | Light | Warm charcoal | Design reference |
| --- | --- | --- | --- |
| `overview-building` | [GTK](overview-building-light.png) | [GTK](overview-building-charcoal.png) | [14-monitor-overview.png](../../../../design/mockups/14-monitor-overview.png) (light) |
| `overview-no-groves` | [GTK](overview-no-groves-light.png) | [GTK](overview-no-groves-charcoal.png) | [14-monitor-overview.png](../../../../design/mockups/14-monitor-overview.png) (layout only; scripted service failure) |
| `overview-quiet` | [GTK](overview-quiet-light.png) | [GTK](overview-quiet-charcoal.png) | [14b-monitor-overview-dark.png](../../../../design/mockups/14b-monitor-overview-dark.png) (charcoal) |
| `apps-rust-open` | [GTK](apps-rust-open-light.png) | [GTK](apps-rust-open-charcoal.png) | [14c-monitor-apps.png](../../../../design/mockups/14c-monitor-apps.png) (light) |
| `end-waiting` | [GTK](end-waiting-light.png) | [GTK](end-waiting-charcoal.png) | [14e-monitor-end-dark.png](../../../../design/mockups/14e-monitor-end-dark.png) (dark; #357, differences below) |
| `search-results` | [GTK](search-results-light.png) | [GTK](search-results-charcoal.png) | [14l-monitor-search.png](../../../../design/mockups/14l-monitor-search.png) (light; #1097, differences below) |
| `search-empty` | [GTK](search-empty-light.png) | [GTK](search-empty-charcoal.png) | [14r-monitor-no-results-dark.png](../../../../design/mockups/14r-monitor-no-results-dark.png) (dark) |
| `processor-building` | [GTK](processor-building-light.png) | [GTK](processor-building-charcoal.png) | [14d-monitor-processor.png](../../../../design/mockups/14d-monitor-processor.png) (light) |
| `memory-building` | [GTK](memory-building-light.png) | [GTK](memory-building-charcoal.png) | [14f-monitor-memory.png](../../../../design/mockups/14f-monitor-memory.png) (light; #1090) |
| `graphics-shared` | [GTK](graphics-shared-light.png) | [GTK](graphics-shared-charcoal.png) | [14g-monitor-graphics-dark.png](../../../../design/mockups/14g-monitor-graphics-dark.png) (dark; #1091) |
| `power-battery` | [GTK](power-battery-light.png) | [GTK](power-battery-charcoal.png) | [14j-monitor-power-dark.png](../../../../design/mockups/14j-monitor-power-dark.png) (dark; #1094) |
| `startup-apps` | [GTK](startup-apps-light.png) | [GTK](startup-apps-charcoal.png) | [14k-monitor-startup.png](../../../../design/mockups/14k-monitor-startup.png) (light; #1095, Groves deferred per RFC Q7) |
| `all-processes` | [GTK](all-processes-light.png) | [GTK](all-processes-charcoal.png) | [14m-monitor-all-processes.png](../../../../design/mockups/14m-monitor-all-processes.png) (light; #1096) |

From the workspace root in the Fedora build environment, with Sway and grim:

```sh
cargo build --locked -p alder-monitor --features fixture
for scheme in light charcoal; do
  for fixture in overview-building overview-no-groves overview-quiet apps-rust-open processor-building; do
    cargo xtask shot --out "docs/evidence/apps/monitor/$fixture-$scheme.png" --size 1300x828 -- \
      target/debug/alder-monitor --scheme "$scheme" --fixture "$fixture"
  done
done
```

`charcoal` and `dark` name the same style. These captures use the development icon theme, the design’s app icons and eleven Monitor glyphs under `apps/monitor/data/icons/` from [Lucide](../../../../design/assets/symbolic/LICENSE-Lucide.txt), using the paths in `design/mockups/src/icons.js` with the symbolic stroke treatment of `tools/build-kit-icons.mjs`.

## Comparison, light first

- The building and quiet captures show just the window, not the surrounding desk. The sidebar and footer, three ranges, four cards, six ranked groups, two running groves with meters and three laptop rows are present. The processor and graphics areas, segmented memory bar and legend and two network traces now fill the cards. Search, menu and range changes are inactive. Overview, Apps & groves and Processor are populated.
- #355 takes identities, state and limits from the scripted Groves port. Its tiles are R and W (name initials), not the reference’s F and U (distributions). `overview-building` adds stopped `docs` below the two running groves. It has no meters, does not count as running and pushes the laptop section down. The six-row cut, counts and usage are unchanged.
- `overview-no-groves` uses the building counters with the unavailable fake. The kit empty state and Open Groves remain. No grove names, limits, build attribution, combined count or memory split; the last two app slots show Calendar and Mail, fixture names for the otherwise unseen background apps. This is the Overview, not 14q’s Apps & groves page. The ordinary launch asks Groves since #438. No real grove, VM or service recovery test here.
- Each trace has the 61 samples from #351. The kit smooths the lines, clips them to GTK corners and uses a dashed upload stroke. The memory meter uses the kit’s whole-percent grid and rounded ends rather than the mockup’s continuous widths; its two lighter shades use the chart fill token and twice that opacity. The model measures the three shares in permille and rounds cumulative boundaries so the segments sum to the used share. In the two fixtures the legends give 7.1 + 5.9 + 1.4 = 14.4 GB and 6.9 + 1.2 + 1.4 = 9.5 GB.
- Kit differences: symbolic Monitor brand, different app artwork and smaller app/hero icons, flat grove tiles, GTK text weights, wrapping, card and column spacing, pills, row heights and meter lengths. The two cross-scheme captures have no separate design.
- #351's model and the shared quantity formatters are authoritative. Fractional GB below one appear in MB; 1.0 GB prints as 1 GB. The quiet sidebar shows 200 and 300 KB/s rather than 0.2 and 0.3 MB/s. Quiet Terminal (0.3%) precedes rust (0.1%). Grove CPU use reflects the actual fixture counters: 0.096 cores for busy work and 0.012 for each quiet grove, not 0.1. The temperature has no fan caption: the model has no fan source.

For #352, in a private Sway session with a test `dev.alderlinux.Groves.desktop` on `XDG_DATA_DIRS`, Tab and Enter on Open Groves and each of the two chevrons recorded three launches. Tab and Enter from Overview selected the empty Apps & groves page. This did not exercise an installed Groves, a container or real sampling.

## Apps & groves · #356

Check light against 14c first. Charcoal has no separate drawing. The fixture has 214 process records, eight apps, two running and two stopped groves. Its 16 rust processes include eight identical rustc commands (47.2%, 3.4 GB, 36 MB/s). The parent’s 5.1 GB and 38 MB/s come from the cgroup, **not** the sum of the child rows. Search matches displayed names, not hidden arguments. Activating a heading sorts on raw quantities; missing values come last in either direction. The Network column disappears with no source. An unreadable worker’s I/O suppresses the combined command’s Disk figure, not the cgroup’s independent reading.

In a separate headless Sway run, keyboard navigation filtered to Chrome, cleared the query, sorted by memory, collapsed and reopened rust, cancelled the first confirmation and accepted the second. The sample then showed 198 processes, one running grove and three stopped. No real grove was affected. A no-fixture charcoal run in the isolated Fedora container showed ten processes under System; memory and processor use changed on successive readings, with no Network column and no grove actions. This environment had no desktop app scopes.

Differences from 14c:

- Window only. As above, kit artwork, brand, fonts, controls and spacing differ. R/W initials and a combined Grove/status pill, no distro guess. The switch shows By app; All processes, menu and hover End actions are out of this slice. The numeric columns move right into that space. Header and in-place action footers wrap kit usage rows; the stock table cannot embed buttons under one group.
- The pictured commands account for 15 of the stated 16 processes. The sample adds init and shows two shells and two watchers separately rather than combining unlike commands. Multiplicity is inline. These extra rows and four background apps require scrolling. System (1.4%) sorts above work (0.8%), not last. App and System details use known counts rather than inferring services or which windows are in groves. The shared formatters show 0%, KB/s and MB instead of trailing decimal zeroes and sub-unit fractions. Static captures say **Sample data** rather than promising updates. Only the live page says “Updated every second”.
- Stop grove asks before calling `Groves::stop`; in fixtures only the scripted service and sample change. `named_open_preserves_the_door_and_generic_open_activates` checks the generic and named shared launch plans with a fake launcher. No installed Groves, real stop, container, VM, End/Force quit or replacement test here. #438 owns the real service; #357 owns process termination.

## Open in Monitor · #480

`alder-monitor --grove rust` or `alder-monitor --app org.example.Editor` opens **Apps & groves** in the existing window, or waits for the first process partition in a new one. A request clears the search field, keeps the sort order and selects the exact group id. A grove opens in place. A stopped grove or a missing id leaves the page unselected; it is not a subscription to a future launch. Plain activation presents the window without changing pages.

| Shell command after building with `--features fixture` | Light | Warm charcoal | Reference |
| --- | --- | --- | --- |
| `target/debug/alder-monitor --fixture apps-rust-open --grove rust` | [GTK](door-rust-light.png) | [GTK](door-rust-charcoal.png) | [14c](../../../../design/mockups/14c-monitor-apps.png) |

```sh
for scheme in light charcoal; do
  cargo xtask shot --out "docs/evidence/apps/monitor/door-rust-$scheme.png" --size 1300x828 -- \
    target/debug/alder-monitor --scheme "$scheme" --fixture apps-rust-open --grove rust
done
```

Light first, then charcoal. The selected parent adds the kit’s soft accent to 14c’s expanded rust group. The 16-process footer, 50% processor figure and seven grouped child rows are unchanged from [#356](#apps--groves--356). The same differences apply: window only, R rather than distro artwork, combined status chip, extra process rows and scrolling, different type, controls, spacing and number formatting. **Sample data**, not a live update promise. No hover End/menu or All processes here. There is no separate dark drawing. A separate `--app background-4` capture scrolled the selected Music row into view without expanding it.

### Activation checks

Monitor uses `alder_apps::door::parse` on the command line and for the `open` GApplication action (one string array of the same arguments). The normal launcher uses `Door::to_args` with the desktop entry’s executable. The unrelated file-based `org.freedesktop.Application.Open` method is not a second grammar: Monitor reports and ignores files and URIs. Invalid command lines exit 2 before registration; invalid action arguments leave the window alone. A fixture is non-unique and cannot be a service.

In an isolated, network-disabled Fedora container with headless Sway and a private `dbus-run-session`, a temporary copy of the service file pointed `Exec` at the test binary with `--gapplication-service`. These were the cold activation and warm launch:

```sh
gdbus call --session --dest dev.alderlinux.Monitor --object-path /dev/alderlinux/Monitor \
  --method org.freedesktop.Application.ActivateAction open "[<['--grove','rust']>]" '{}'
# After typing nosuchprocess in Search (No matches):
target/debug/alder-monitor --app org.example.Absent
```

The filter cleared, System returned and nothing was selected. The bus owner PID and Sway window id stayed the same through the repeat, an invalid grove, a conflicting action, a file Open and plain activation. A simultaneous fixture made a second window without taking the name. After closing both, `target/debug/alder-monitor --grove rust` also opened Apps & groves cold and `--app chrome` reused it. The container had no app scopes or real groves: those checks exercised delivery and misses, not successful live attribution.

In the same kind of private display and bus, `ALDER_TEST_MONITOR_DOOR=1 cargo test --locked -p alder-monitor --features fixture open_action_reuses_the_filtered_window_and_rejects_files` exercised the action against `processor-building`, not a worker. It checked an app selection, a filter, invalid requests, a repeated grove expansion and a stopped grove. Without the opt-in the GTK body does not run. No personal desktop, installed service, VM, live Groves client (#438), image or replacement test.

## Real groves · #438

| Real grove, in the dev VM | Reference |
| --- | --- |
| [Overview](real-groves-overview.png) | [14-monitor-overview.png](../../../../design/mockups/14-monitor-overview.png) |
| [Apps & groves, rust open](real-groves-apps.png) | [14c-monitor-apps-groves.png](../../../../design/mockups/14c-monitor-apps-groves.png) |

On 22 December, in the dev VM (8 virtual CPUs, 8 GB), a grove made by Groves from the fedora catalogue entry ran six parallel loops of `gcc -O3`. A release build of Monitor was copied into the home directory; it is not in the image. The Overview lists `rust` first with its compiler processes, and the Groves card shows its use against the machine's cores, since this grove has no limits.

One recorded sample, taken on the machine with the same `attribute` call the model makes: the three groups held 272 processes, 206 960 000 µs of processor time and 2 550 964 224 bytes, equal to the whole table in all three. 38 processes were under the grove's cgroup and 38 were in its group.

- Groves exited after its thirty idle seconds; the rows and figures stayed.
- With Groves' activation replaced by a failing one and Monitor restarted, the card said "Groves is unavailable" while the build ran. With activation restored the grove came back within 16 seconds, without restarting Monitor. The band of 14q and the row named "Other" are #1099.

Differences from the mockups: no headline, because the grove has no limit; the grove's tile is its initial, not the distribution mark; no build command or elapsed time, which Groves does not report; a command is the program's name alone, without its subcommand; Stop grove is insensitive for a real grove until a stop can name the grove it was shown for; the sidebar's app mark is missing because nothing of Monitor's is installed. The system volume reads 31.9 of 31.9 MB, which is wrong: Monitor measures `/`, the image's read-only root. Not run: a grove with limits, a limit changed while Monitor is open, an adopted box, a reference machine.

## Processor · #358

Compare light first with 14d. The kit stack ends at **58%**: rust 50%, Apps 6%, System 2%. The strip shows in use, speed, temperature, process and thread counts, and uptime. The twelve cards are six across. The R on the first six comes from a scripted effective CPU set of 0–5, not the six-core quota. In a separate private Sway session Tab and Enter opened Overview from `processor-building` and returned to Processor with the same readings.

- The machine counter supplies the top line. The model uses the same cgroup rates as Apps & groves, counting nested scopes of the same app once. It takes differences of cumulative shares in permille, leaving the remainder to System (labelled **Other** with Groves unavailable). The remainder is not a separate kernel counter. Unreadable, overlapping or inconsistent group rates, or no identifiable groups, give a total-only trace. A new split starts after such a gap or a change of bands. A failed or late poll breaks the histories; a core counter reset breaks that core’s trace. The horizontal span is the number of one-second samples available, at most 60.
- Only a measured grove cpuset that is a nonempty proper subset of the measured root cpuset marks cards. The root set maps the machine’s ordered readings to CPU numbers, including gaps. Without it, positions label cards but do not establish affinity. The caption describes one restricted grove in name order. A quota alone says “rust may use the time of 6 cores”. Only matching measured sets add “on any of them”. The ordinary launch asks Groves since #438.
- Only a complete match of the process snapshot to thread counts by PID **and start time** yields a thread total. Speed, maximum speed, processor temperature and uptime need their own readings. Temperature uses the existing Monitor Celsius display pending [#1069](https://github.com/alderlinux/alder/issues/1069). No fans, live build annotation or inferred processor model. The checks used scripted counters, synthetic process identities and headless fixtures, not a live desktop, real grove, VM, hardware sensor or replacement test.

Differences from 14d:

- Window only, not the desk. The kit uses the symbolic brand and smaller glyphs, GTK type, alignment, spacing, radii and window controls. The disabled search, menu, hour and day controls follow Overview. The headline uses the supplied short name Ryzen and reports the measured 50% instead of inferring that the other six cores are idle. The strip omits the unsupported fan caption and prints 2816 without a separator. The core caption does not attribute pinning to a Groves setting.
- The chart uses the last 60 samples, not 61 endpoints, and ends at the printed legend rather than the random drawing’s endpoint. The small traces use the drawing’s 31 whole-percent samples. Kit guides, axis positioning, legend dots, fills, stroke and smaller core traces differ. The stack fills are twice, once and half the chart fill token. Secondary chart, strip and core labels use `ink-2`: token contrast on `paper` and `paper-raised` is 6.10:1 and 6.48:1 in light, 6.96:1 and 6.15:1 in charcoal (solid colours, not measured pixels). R is the grove initial, not the F distribution tile; it follows the core name rather than preceding it. Charcoal has no separate drawing.

## Live window · #354 (before the #355 empty card)

| No fixture | Light | Warm charcoal | Reference |
| --- | --- | --- | --- |
| Development machine, isolated Fedora containers | [No non-loopback interface](live-light.png) | [Interface present](live-charcoal.png) | [14-monitor-overview.png](../../../../design/mockups/14-monitor-overview.png) |

On 18 December the default build ran without a fixture under headless Sway (1300×828, GTK Cairo, grim, WSL2, 32 logical CPUs). Compare the processor trace, used memory, disk activity and `/` capacity. The light run used `--network=none`; in charcoal the network card shows a measured zero after a burst. Neither container had a systemd desktop app scope, UPower battery or a grove. The live layout omits missing cards and redistributes their width. There is no assumption of a build, idle machine, processor model or installed release. No memory split is drawn when the sums do not reconcile. Graphics, temperature, fans, power draw and actual grove integration were not wired here.

With the light Overview open, four seconds after launch, the change in fields 14 + 15 of `/proc/<pid>/stat` for Monitor was **73 ticks** at 100 Hz over **60.007 s**: **1.22% of one core**. An earlier networked charcoal check was 21 ticks in 12.004 s (1.75%). Development profile with debug info disabled, during local checks. These are observations, not the reference-machine comparison, background budget or a real Alder session.

`cargo test --locked -p alder-monitor-model sampling` replays four snapshots of development-machine CPU ticks, memory and non-loopback traffic. Scope identities, desktop entry, battery and storage counters in the other tests are synthetic. The model groups two scopes with nested processes into one desktop row. Live reads use the catalogue refreshed once a minute, per-scope counters, and up to 60 one-second rates. A missing or late observation breaks the trace; no history is written.

## End and Force quit · #357

`end-waiting` is sample data: Chrome was asked to close ten seconds ago. A
fixture never signals a process. Differences from 14e:

- The "Ending" pill sits beside the title; 14e puts it on the second line.
- Chrome's row is not highlighted as selected.
- The alert is the kit's confirm: smaller title, left-aligned text and a soft
  red Force quit where 14e fills it.
- End and "Force quit…" are buttons at the end of the row (14c: shown on hover
  and keyboard focus). 14c's menu button is not built.
- End asks the row's windows to close, and signals only processes that have
  no window (#1411). With a window still open the alert adds "It may be
  asking you something, such as whether to save: look at its window first.",
  which 14e does not draw.
- The app icons and the two-part "Grove" and "Running" chips differ as they do
  in `apps-rust-open`.


**In the dev VM** ([screenshot](real-end-offer.png)), with two scripted apps in
their own `app-*.scope` units and the buttons pressed through AT-SPI: End sent
the terminate signal to both; the one that exits on it left the list, and the
one that ignores it showed "Ending", then the alert after ten seconds. Keep
waiting left it running, "Force quit…" brought the alert back and Force quit
killed it. A process another user owns was not tried: the image does not
install `alder-admind`, so ending one is expected to fail.

**Unsaved work, in the dev VM (#1411)** ([screenshot](real-end-question.png)).
Scripted GTK windows in their own `app-*.scope` units: End on the one that asks
on close brought up its question, sent no signal and left it running; after
ten seconds Monitor's alert added that it may be asking something. The one
that closes cleanly exited on the request. The one that ignores it was offered
Force quit, which killed it and nothing else. A process with no window got
`SIGTERM`. No real editor, Chrome, X11 or Flatpak app was tried.

## Search · #1097

Sample data. Differences from 14l and 14r:

- Names and folders are searched (#1420). A folder is the one a process is in
  now, which is its starting folder unless it has moved; a result found that way
  shows it. Command arguments are not searched, and 14r's "Search files in
  Files" button waits for Files to have a search (#407).
- The sample has no `rustup`, so two processes match where 14l draws three.
- Each group's count sits beside its title. The "Grove" and "Running" chips
  are one chip, and the grove's monogram differs as in `apps-rust-open`.
- Results have End on hover and keyboard focus, which 14l does not draw.


## Storage · #1092

`storage-drives` in both schemes is sample data. Differences from 14h:

- A drive's bar shows used and free. The split into Apps, Groves, Your files
  and System is not built (#1428).
- No drive model, health or temperature: the shared readings carry none
  (#1428). The header therefore does not call the drive healthy.
- The header names the program writing the most, not "the build". There is no
  note under the chart, and 1 hour and 1 day are not selectable.
- The axis ends on a round figure and is labelled with its unit.
- Every writer has the same drive icon, and a grove's programs all say "in
  rust" where 14h leaves it off the second.
- The USB stick has a volume name rather than a maker's.

`real-storage-writing.png` is the live window in the dev VM while `dd` wrote
1 GB files: the write showed on the chart and `dd` was listed. Capacity and
free space matched `df` for `/var`. The Files window was not compared, and no
removable drive or second disk was attached.

## Network · #1093

`network-connected` and `network-several` in both schemes are sample data.
Differences from 14i:

- One figure, Connection. Signal, link speed, address and today have no shared
  source yet (#1438).
- The header gives the two rates, not who shares them. There is no note under
  the chart, and 1 hour and 1 day are not selectable.
- The axis is labelled with its unit and has one guide line.
- The groves carry their own monograms and no line about what they are doing;
  System has no description. The sample's second grove, `work`, is listed.
- The app list exists only in samples: nothing without privilege measures
  network use by app.

With several connections the figure is a menu (`network-several`), which 14i
does not draw. Which connection is shown first is the one that has moved the
most since boot, and the kind (Wi-Fi, Wired) is read from the interface's name.
Container and virtual-machine interfaces are left out by name. An interface
replaced under the same name with a higher counter cannot be told apart.

## Graphics · #1091

`graphics-shared` in both schemes is sample data. Compare charcoal first with
14g (light has no separate drawing).

- Renders the graphics use area chart and renders the dashed video-memory trace
  only when a non-zero capacity denominator is present (MN2).
- Shows memory, speed, temperature (through `alder_domain::quantity::temperature`
  in the session's measurement locale), and driver only where sourced; shows
  the shared-memory note only on positive evidence (`memory_shared`).
- Feeds the same GPU readings to Overview, and omits Graphics from the sidebar
  when no GPU use can be read (including the first tick or counter reset of an
  `EngineTime` driver).
- Deduplicates DRM clients by `ProcessRef` (including shared file descriptors)
  and attributes Alder's shell and KWin, apps, and groves where present.

## Power · #1094

`power-battery` in both schemes is sample data. Compare charcoal first with 14j
(light has no separate drawing). Differences from 14j:

- Charge limit shows the threshold (`80%`) without the `"after Tuesday"`
  schedule (Monitor RFC Q13: no source schedules a charge limit).
- `"Using the most power"` attributes only apps and groves from measured
  processor and graphics use, bounded by the measured draw (MN10); there is no
  fabricated `"Screen"` power estimate.
- Power mode changes happen only on an explicit user click for an offered mode
  (MN6); refusal leaves the confirmed mode unchanged and shows a warning banner.
- All four hardware shapes (battery + meter, battery plugged in without meter,
  meter-only desktop, and neither battery nor meter — where Power is omitted
  from the sidebar per RFC Q5) are covered by model tests.
