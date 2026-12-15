# Groves · overview and first run (#1047)

15 December 2026. Running GTK debug build, **synthetic** data, no Podman engine. Compare the actual window with the [approved references](../../../../design/milestones.md#native-groves-windows), not the desktop behind the earlier 08 scenes.

| Check | Light | Warm charcoal |
| --- | --- | --- |
| DP-08J-1/2, DP-M1-4-1 | [Overview](overview-light.png) · [design](../../../../design/mockups/08j-groves-overview.png) | [Overview](overview-dark.png) · [design](../../../../design/mockups/08j-groves-overview-dark.png) |
| DP-08K-1/2 | [First run](first-light.png) · [design](../../../../design/mockups/08k-groves-first-run.png) | [First run](first-dark.png) · [design](../../../../design/mockups/08k-groves-first-run-dark.png) |

- Each card names its grove, distribution and state. Tab four times to focus `work`, then Down to `rust-dev`. The copper ring and enabled Open terminal move; Default stays on `work`. Another Tab shows the control focus inside the card. Ctrl+F, `rust` narrows the results; Escape leaves search. No launch.
- At [1260 × 556](overview-compact.png) the two 488 × 200 cards fit, with 16 px between them. Before this change the second column and window controls ran off the right edge. The same window resized down to [920 × 720](overview-narrow.png) and back; the grid reflows rather than holding the previous column count. At 1440 × 840 the cards are 578 px wide. The four metric tracks use 3:3:3:4 rather than the design's 1:1:1:1.36. Unknown readings stay distinct from zero.
- The first-run mark, title, copy, New grove button, starter tiles and hint share a centre line. No empty Groves heading. The starter tiles [wrap at 810 × 804](first-narrow.png). The Library still reports zero counts. The free-space figure is local to the test environment, not a measurement of any grove.

## Reproduce

Build `cargo build --locked -p groves` in the Fedora build environment. Use a fresh private bus, HOME and XDG directories with network disabled, the checkout available at its build path for icon lookup, and the Alder theme from `image/rootfs/usr/share/icons`. Use headless Sway (pixman, `default_border none`, one tiled app, 1440 × 840 at 1× unless noted), `GDK_BACKEND=wayland`, `GSK_RENDERER=cairo`, `ALDER_BLUR=0`. Run `wtype -s 60000` in the background to keep a keyboard connected. Set `GROVES_DARK=1` for charcoal only.

Run `GROVES_FIXTURE=1 target/debug/groves` for the overview, or `GROVES_FIXTURE=empty target/debug/groves` for first run. With the window settled, use `wtype -k Tab` four times then `wtype -k Down` for the focused overview, no keys for first run or the narrow shots. Capture with `grim` at the output's own scale.

These checks do not establish live readings, a complete state matrix, a real screen reader session, installation or shell integration. The [wider frame issue](https://github.com/alderlinux/alder/issues/524) remains open.
