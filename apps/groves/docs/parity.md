# Visual parity with the v3 mockups

Mockups are in [`docs/design/`](design), copied from `alderlinux/alder`. Screenshots are in
`docs/screenshots/`, drawn by the app itself (`GROVES_SCREENSHOT`, GTK's Cairo renderer, 1320x780). Real Podman 5.7 with
Alpine 3.21 groves stands in for the mockup's Ubuntu, Fedora, Arch and Debian ones.

| Mockup | Screenshot | Gaps that remain |
| --- | --- | --- |
| 08-groves | `groves-all.png`, `groves-all-dark.png` | Library section present (Exported apps, Images). Two equal columns at this width, one when narrow, three when wide. No Default chip shown in these shots (appears once a default is chosen). Stat cells show "not measured" briefly until Podman has sized the writable layer. No window shadow or rounded outer corners; shots are the window alone on no wallpaper. |
| 08b-grove-detail | `groves-detail.png`, `groves-detail-dark.png`, `groves-exported-apps.png` | Sparklines, disk bar, Change-limits links, Exported group, Maintenance and History are in. The mockup's "Exported to Alder" is "Exported to this desktop". The Images page lists every image on the machine, which the mockup does not show. |
| 08c-grove-create | `groves-new.png` | Dialog is one scrolling page; the curated names are a proposal and unverified. |
| 08d-grove-update | `groves-update.png` | Progress is an indeterminate bar with a step line; the per-package list is behind Show log. |
| 08e-groves-launcher | not applicable | The launcher is the shell's, not the app's. |
| 08f-groves-terminal-code | not applicable | The [current mockup](../../../design/mockups/08f-groves-terminal-code.png) shows Alder Terminal and VS Code in the same grove (12 December 2026, [#492](https://github.com/alderlinux/alder/pull/492)). [Terminal](../../../docs/rfcs/2026-12-12-alder-terminal.md) owns the tab, title and colour; the shell owns the preview chip. Groves [requests the tab](design.md#what-each-action-does) through `alder-apps`. Until Terminal ships, the image has no terminal and Groves shows "No terminal is installed". |
| 08g-groves-first-run | `groves-first-run.png`, `groves-first-run-dark.png` | Hero is smaller than the mockup and has no app icon above it; the sentence stops before "Alder itself stays unchanged...". The curated cards show the suggested name, not "apt, long-term support". The sidebar shows an empty GROVES heading and the header buttons stay visible. The hint line is as specified. |
| 08h-groves-states | `groves-error.png`, `groves-delete.png`, `groves-update.png` | Stopped, Running, Creating, Updating, Image missing and Error are all drawn; there is no side-by-side sheet of states. |
| 08i-groves-in-the-shell | not applicable | Taskbar, notifications and overview belong to the shell. |

## Header bar and window controls
Done in Groves' rules (`style.rs`): soft rounded buttons filled with `fill-2`, square rounded window
controls, a hairline divider before them, no header shadow. Not possible in the stylesheet alone:
the controls' exact glyphs and spacing (the compositor or libadwaita draws them), the mockup's
drop shadow and window radius (the compositor's), and moving the search field into the bar.

## Fonts
Inter and JetBrains Mono (variable, SIL OFL 1.1, licences in `data/fonts/`) are embedded. At start
the app writes them to `$XDG_CACHE_HOME/groves/fonts` and points `FONTCONFIG_FILE` at a small
file that includes the host configuration plus that directory, since GTK cannot load fonts from
memory. The Flatpak also installs them to `/app/share/fonts`. Inter's optical-size axis is left to
fontconfig, which does not select the Display cut by itself, so large text may differ slightly.

## Tokens
The stylesheet is `alder-ui`'s (the palette, the monogram, chip, status pill, empty state and toast) plus Groves' own rules in `groves-ui/src/style.rs`, all read from the workspace's `design/tokens.json` at run time, with its one dark palette, warm charcoal. The accents other than copper are not generated; choosing them is Settings' job.
