# Monitor Overview · #352 and #353

These are GTK windows running with **sample data**, not a live machine or an Alder session. The default launch still shows “No readings yet”. See [the source probes](sources.md) for the separate question of which counters can be read.

| Fixture | Light | Warm charcoal | Design reference |
| --- | --- | --- | --- |
| `overview-building` | [GTK](overview-building-light.png) | [GTK](overview-building-charcoal.png) | [14-monitor-overview.png](../../../../design/mockups/14-monitor-overview.png) (light) |
| `overview-quiet` | [GTK](overview-quiet-light.png) | [GTK](overview-quiet-charcoal.png) | [14b-monitor-overview-dark.png](../../../../design/mockups/14b-monitor-overview-dark.png) (charcoal) |

From the workspace root in the Fedora build environment, with Sway and grim:

```sh
cargo build --locked -p alder-monitor --features fixture
for scheme in light charcoal; do
  for fixture in overview-building overview-quiet; do
    cargo xtask shot --out "docs/evidence/apps/monitor/$fixture-$scheme.png" --size 1300x828 -- \
      target/debug/alder-monitor --scheme "$scheme" --fixture "$fixture"
  done
done
```

`charcoal` and `dark` name the same style. These captures use the development icon theme, the design’s app icons and five Monitor glyphs under `apps/monitor/data/icons/` from [Lucide](../../../../design/assets/symbolic/LICENSE-Lucide.txt), using the paths in `design/mockups/src/icons.js` with the symbolic stroke treatment of `tools/build-kit-icons.mjs`.

## Comparison, light first

- The capture is just the window, not the surrounding desk. The sidebar and footer, three ranges, four cards, six ranked groups, two running groves with meters and three laptop rows are present. The processor and graphics areas, segmented memory bar and legend and two network traces now fill the cards. Search, menu and range changes are inactive. Other sidebar pages are empty.
- Each trace has the 61 samples from #351. The kit smooths the lines, clips them to GTK corners and uses a dashed upload stroke. The memory meter uses the kit’s whole-percent grid and rounded ends rather than the mockup’s continuous widths; its two lighter shades use the chart fill token and twice that opacity. The model measures the three shares in permille and rounds cumulative boundaries so the segments sum to the used share. In the two fixtures the legends give 7.1 + 5.9 + 1.4 = 14.4 GB and 6.9 + 1.2 + 1.4 = 9.5 GB.
- Kit differences: symbolic Monitor brand, different app artwork and smaller app/hero icons, flat grove tiles, GTK text weights, wrapping, card and column spacing, pills, row heights and meter lengths. The two cross-scheme captures have no separate design.
- #351's model and the shared quantity formatters are authoritative. Fractional GB below one appear in MB; 1.0 GB prints as 1 GB. The quiet sidebar shows 200 and 300 KB/s rather than 0.2 and 0.3 MB/s. Quiet Terminal (0.3%) precedes rust (0.1%). Grove CPU use reflects the actual fixture counters: 0.096 cores for busy work and 0.012 for each quiet grove, not 0.1. The temperature has no fan caption: the model has no fan source.

For #352, in a private Sway session with a test `dev.alderlinux.Groves.desktop` on `XDG_DATA_DIRS`, Tab and Enter on Open Groves and each of the two chevrons recorded three launches. Tab and Enter from Overview selected the empty Apps & groves page. This did not exercise an installed Groves, a container or real sampling.
