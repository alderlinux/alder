# Alder design

This folder holds Alder's design language: what it is, what each milestone looks like, the tokens, the type, the marks, the wallpapers, the icons and the mockups.

**Design language v3 was approved by the owner on 10 December 2026.** On **28 December 2026**, the owner approved the **v4 visual craft elevation** ([`mockups/v4/`](mockups/v4/README.md), [RFC #1542](../docs/rfcs/2026-12-28-visual-crispness-and-materials.md)), tightening copper restraint (tinted copper tiles with `2px` top rules, non-copper warm linen folders), standardizing the Strop copper left selection rail, widening Warm Charcoal depth, and replacing box-in-box cages with borderless editorial telemetry. On **1 January 2027** the owner settled the direction ([RFC](../docs/rfcs/2027-01-01-settled-direction.md)): KWin and Alder's GTK 4 shell stay, with floating windows, the 52 px taskbar and the v3 and v4 language as drawn; the launcher grows into a palette and a shortcut guide is added; Files, the text editor and the system monitor are borrowed apps under Alder's theme. The scenes for it are [`22`](mockups/22-settled-desk.png) to [`26b`](mockups/26b-borrowed-apps-dark.png). The niri proposal of 31 December 2026 ("Path B") was withdrawn and its mockup gallery removed. Start with these documents:

| Document | What it is |
| --- | --- |
| [`v3.md`](v3.md) | The language: the taskbar, the launcher, quick settings, notifications, the overview, type, colour, material and motion; what each element needs from KWin and GTK; and the [decisions](v3.md#decisions) |
| [`milestones.md`](milestones.md) | What Alder looks like at Phase 0, M1, M2 and 1.0, image by image, with the acceptance points for each |
| [`groves.md`](groves.md) | The Groves specification as the design wrote it. The copy the app is built to is in [its repository](https://github.com/alderlinux/alder/blob/main/apps/groves/docs/design.md); this one governs what Alder's shell shows of a grove |

## The language in one screen

![The desk in light](mockups/02-desk.png)

- **One docked taskbar**, full width, 52 px high: the Alder mark, the app grid button, the pager; one icon for each app, with a mark for each window; the tray chevron, the status group and the clock. Previews on hover.
- **Panels open from it** and float 8 px above it: the launcher (centred), quick settings (above the status group), the notification centre and calendar (above the clock), toasts.
- **Frost**: shell surfaces let the wallpaper through, blurred. Without blur they are the same colours, opaque. Windows are never translucent.
- **Light is the hero.** Dark is one theme, warm charcoal. Seven accents; copper is the default.
- **Inter** for the interface, **JetBrains Mono** for code. The serif, Fraunces, is for the brand only: the lock-screen clock, first-run setup, Welcome and the website.
- **Other people's apps keep their own frames**, in Alder's colours where they take them.
- **A window that runs in a grove says so**, with the grove chip.

## What is here

| Path | Contents |
| --- | --- |
| [`tokens.json`](tokens.json) | Version 3.2. Colours (light, dark, seven accents, the grove colours, the chart, syntax and terminal colours, frost), radii, spacing, type, motion and the shell's metrics. The source of every value |
| [`mockups/`](mockups) | 164 v3 reference images, plus the 5 approved [v4 visual craft scenes](mockups/v4/README.md) (`mockups/v4/`) |
| [`mockups/22-settled-desk.png`](mockups/22-settled-desk.png) to [`26b`](mockups/26b-borrowed-apps-dark.png) | How Alder looks in the direction settled on 1 January 2027: the desk, the palette, the shortcut guide, the display question and the borrowed apps (11 images; [the points](milestones.md#the-settled-desk-22-to-26)) |
| [`mockups/src/`](mockups/src) | The pages, the kit and the styles the images are rendered from |
| [`parity.md`](parity.md) | The points that hold everywhere, and how the points under each image are named |
| [`fonts/`](fonts) | Inter, JetBrains Mono and Fraunces, variable, with their licences |
| [`assets/alder-mark.svg`](assets/alder-mark.svg) | The mark, in two colourings |
| [`assets/wallpapers/`](assets/wallpapers) | Fen, at dawn, at dusk and at night (with the moon); `alder-wallpaper` swaps them by sunrise and sunset |
| [`icons.toml`](icons.toml) | Every symbolic icon Alder draws, and how to add one. `tools/build-icon-theme.mjs` turns it into the `Alder` icon theme (`image/rootfs/usr/share/icons/Alder`); CI fails a hand edit. |
| [`assets/app-icons/`](assets/app-icons), [`assets/symbolic/`](assets/symbolic) | Alder's app icons, exported from the kit; the symbolic set, which is Lucide |
| [`diagrams/`](diagrams) | The architecture and roadmap diagrams used in the documents |

Not drawn in v3, and so not yet a contract: the lock screen and the login screen, the decorated frame of a KDE or X11 window, several monitors, and the empty, waiting and failed states of every surface but Groves. Each has an issue that draws it before it is built.

## The rules that do not change

1. **One source.** Every colour, radius, size and duration in Alder's stylesheet, its KWin effects, its lock screen and its website comes from `tokens.json`.
2. **The mockups are the contract.** What a milestone builds is compared with them point by point before the milestone closes ([design parity](../docs/design-parity.md)).
3. **Accent means "you are here".** It marks focus, selection and the primary action. It is never decoration. The one exception is a quick-settings tile that is on.
4. **Quiet by default.** Nothing moves, badges or glows unless it carries information the user asked for.
5. **Motion is specified, not improvised.** Curves and durations are tokens, shared by the shell and the compositor's effects ([polish programme](../docs/rfcs/2026-12-10-polish-programme.md)).
6. **Every state is drawn**: empty, loading, failed and offline, not only the full one.

## Regenerating

The images are rendered from HTML by a headless Chromium. Rendering the pages again from the sources here reproduces the committed images byte for byte.

```sh
node tools/build-tokens.mjs      # tokens.json -> mockups/src/tokens.css
node tools/build-icons.mjs       # the Lucide subset -> mockups/src/icons.js
node tools/build-icon-theme.mjs  # icons.toml -> the Alder icon theme the image ships
node tools/render.mjs --lint     # mockups/src/*.html -> mockups/*.png, and check each page
node tools/export-assets.mjs     # the kit's mark, wallpapers and app icons -> assets/, and the shipped apps' icons
node tools/build-diagrams.mjs    # the SVG diagrams
```

`render.mjs` needs Node, `playwright-core` and a Chromium; [v3.md](v3.md#sources-and-rebuilding) lists the sources and what each is for.

## Licences

The tokens are MIT. The artwork (the mark, wallpapers, app icons, diagrams and mockups) is CC BY-SA 4.0. The fonts are under the SIL Open Font License and the Lucide icons under the ISC licence; their licence files sit beside them. Chrome, VS Code, Bazaar, GNOME's everyday apps and KDE's apps appear in the mockups as drawn stand-ins, to show where they sit; their names and marks belong to their owners.
