# Grove detail · #1050

15 December 2026. Native GTK with synthetic data. Use the [overview capture setup](../1047/README.md#reproduce) with `GROVES_FIXTURE=1 GROVES_SHOW=rust-dev` (add `GROVES_DARK=1` for charcoal). Capture the initial view without navigating. Compare at 1440 × 840 logical pixels:

| | Approved 08l | Running GTK |
| --- | --- | --- |
| Light | [Design](../../../../design/mockups/08l-groves-detail.png) | [Detail](detail-light.png) |
| Charcoal | [Design](../../../../design/mockups/08l-groves-detail-dark.png) | [Detail](detail-dark.png) |

- **DP-08L-1:** Actions sit alongside the identity. Exports, maintenance and properties are separate. With no history, there are no invented zero lines. `GROVES_SHOW=playground` shows [a stopped grove](stopped.png) with Start, unavailable readings and Not checked. The current native header uses Back and the name rather than the design’s full breadcrumb; the Stop glyph follows the installed icon theme.
- **DP-08L-2:** Four aligned tiles and two columns share the same 28 px insets. Configured limits and check age are secondary to the readings. A unit test covers distinct, unknown, unlimited and duplicate memory limits. The [920 × 720 view](narrow.png) moves actions below the identity and uses two rows of metrics and one column of sections. Resizing back restores the wide layout. At 420 × 740, Tab through the actions and selectable properties to [New tabs](keyboard.png) (11 presses in this session); the page scrolls vertically. No activation required.

Also exercised charcoal at 960 × 840, scale 2. These windows do not prove exports, lifecycle operations, an actual Podman sample stream, terminal integration, translations or large-text support. The wider [detail issue](https://github.com/alderlinux/alder/issues/542) remains separate.
