# Monitor Overview and Apps & groves

## Fixed samples · #352, #353, #355 and #356

These GTK windows use **sample data**, not a live machine or an Alder session. Even `--fixture empty` runs without a worker. See [the source probes](sources.md) for the separate question of which counters can be read.

| Fixture | Light | Warm charcoal | Design reference |
| --- | --- | --- | --- |
| `overview-building` | [GTK](overview-building-light.png) | [GTK](overview-building-charcoal.png) | [14-monitor-overview.png](../../../../design/mockups/14-monitor-overview.png) (light) |
| `overview-no-groves` | [GTK](overview-no-groves-light.png) | [GTK](overview-no-groves-charcoal.png) | [14-monitor-overview.png](../../../../design/mockups/14-monitor-overview.png) (layout only; scripted service failure) |
| `overview-quiet` | [GTK](overview-quiet-light.png) | [GTK](overview-quiet-charcoal.png) | [14b-monitor-overview-dark.png](../../../../design/mockups/14b-monitor-overview-dark.png) (charcoal) |
| `apps-rust-open` | [GTK](apps-rust-open-light.png) | [GTK](apps-rust-open-charcoal.png) | [14c-monitor-apps.png](../../../../design/mockups/14c-monitor-apps.png) (light) |

From the workspace root in the Fedora build environment, with Sway and grim:

```sh
cargo build --locked -p alder-monitor --features fixture
for scheme in light charcoal; do
  for fixture in overview-building overview-no-groves overview-quiet apps-rust-open; do
    cargo xtask shot --out "docs/evidence/apps/monitor/$fixture-$scheme.png" --size 1300x828 -- \
      target/debug/alder-monitor --scheme "$scheme" --fixture "$fixture"
  done
done
```

`charcoal` and `dark` name the same style. These captures use the development icon theme, the design’s app icons and eleven Monitor glyphs under `apps/monitor/data/icons/` from [Lucide](../../../../design/assets/symbolic/LICENSE-Lucide.txt), using the paths in `design/mockups/src/icons.js` with the symbolic stroke treatment of `tools/build-kit-icons.mjs`.

## Comparison, light first

- The building and quiet captures show just the window, not the surrounding desk. The sidebar and footer, three ranges, four cards, six ranked groups, two running groves with meters and three laptop rows are present. The processor and graphics areas, segmented memory bar and legend and two network traces now fill the cards. Search, menu and range changes are inactive. Only Overview and Apps & groves are populated.
- #355 takes identities, state and limits from the scripted Groves port. Its tiles are R and W (name initials), not the reference’s F and U (distributions). `overview-building` adds stopped `docs` below the two running groves. It has no meters, does not count as running and pushes the laptop section down. The six-row cut, counts and usage are unchanged.
- `overview-no-groves` uses the building counters with the unavailable fake. The kit empty state and Open Groves remain. No grove names, limits, build attribution, combined count or memory split; the last two app slots show Calendar and Mail, fixture names for the otherwise unseen background apps. This is the Overview, not 14q’s Apps & groves page. The ordinary launch also uses the unavailable fake until #438. No real grove, VM or service recovery test here.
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

## Live window · #354 (before the #355 empty card)

| No fixture | Light | Warm charcoal | Reference |
| --- | --- | --- | --- |
| Development machine, isolated Fedora containers | [No non-loopback interface](live-light.png) | [Interface present](live-charcoal.png) | [14-monitor-overview.png](../../../../design/mockups/14-monitor-overview.png) |

On 18 December the default build ran without a fixture under headless Sway (1300×828, GTK Cairo, grim, WSL2, 32 logical CPUs). Compare the processor trace, used memory, disk activity and `/` capacity. The light run used `--network=none`; in charcoal the network card shows a measured zero after a burst. Neither container had a systemd desktop app scope, UPower battery or a grove. The live layout omits missing cards and redistributes their width. There is no assumption of a build, idle machine, processor model or installed release. No memory split is drawn when the sums do not reconcile. Graphics, temperature, fans, power draw and actual grove integration were not wired here.

With the light Overview open, four seconds after launch, the change in fields 14 + 15 of `/proc/<pid>/stat` for Monitor was **73 ticks** at 100 Hz over **60.007 s**: **1.22% of one core**. An earlier networked charcoal check was 21 ticks in 12.004 s (1.75%). Development profile with debug info disabled, during local checks. These are observations, not the reference-machine comparison, background budget or a real Alder session.

`cargo test --locked -p alder-monitor-model sampling` replays four snapshots of development-machine CPU ticks, memory and non-loopback traffic. Scope identities, desktop entry, battery and storage counters in the other tests are synthetic. The model groups two scopes with nested processes into one desktop row. Live reads use the catalogue refreshed once a minute, per-scope counters, and up to 60 one-second rates. A missing or late observation breaks the trace; no history is written.
