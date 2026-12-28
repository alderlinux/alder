# Alder v4 Visual Craft Mockups (Approved 2026-12-28)

Approved by the owner on **28 December 2026** as the v4 visual craft elevation on top of [v3](../../v3.md), governed by accepted [RFC #1542](../../../docs/rfcs/2026-12-28-visual-crispness-and-materials.md).

## Reference Scenes

| Scene | Resolution (2×) | What It Governs |
| --- | --- | --- |
| [`01-desktop-dark.png`](01-desktop-dark.png) | `3456×2160` | Dusk Fen desktop, Warm Charcoal 4-tier depth (`#141311` / `#171614` / `#201E1C` / `#292724`) + `1px` top specular rim, Editor with subtle indent guides, active `rust` Terminal, `88%` frosted taskbar with ambient `[F] rust` grove pill, and restrained Quick Settings (tinted copper active tiles + `2px` top accent bar, `20/12/8px` concentric radii, flush `100%` slider, thin `2px` copper media rail). |
| [`02-desktop-light.png`](02-desktop-light.png) | `3456×2160` | Dawn Fen warm parchment desktop, 3-tier floating window elevation, non-copper warm linen folders, quiet borderless `16×16` window controls, and concentric `18/8/10px` light frosted taskbar hover preview with grove chips. |
| [`03-groves-dark.png`](03-groves-dark.png) | `2880×1800` | Groves in Warm Charcoal: deep sidebar (`#171614`) with Strop `2.5–3px` copper left selection rail and proportional storage ribbon, `2px` top grove-dye card rules, borderless hairline telemetry with inline CPU sparklines & thin memory bars (zero nested metric cages), and a single copper CTA on the focused card. |
| [`04-files-light.png`](04-files-light.png) | `2880×1800` | Alder Files in warm parchment light: unified top tab strip inside the window header (~40px saved), warm linen non-copper folder icons, WCAG-AA light grove sidebar chips, flat top-ruled Git project strip, borderless editorial file table with Strop selection rail, and Details pane. |
| [`05-settings-updates-dark.png`](05-settings-updates-dark.png) | `2880×1800` | Settings → System Updates in Warm Charcoal dark: top-ruled copper reboot-ready hero card, hairline release highlights with monospace tags, bootc A/B deployments table (`Next` / `Running` / `Roll back…`), and machined segmented controls (`Stable \| Testing`, `Automatic \| Notify \| Manual`). |

## Regenerating

```sh
CHROME=/path/to/chrome-headless-shell node design/mockups/v4/src/build.mjs
```
