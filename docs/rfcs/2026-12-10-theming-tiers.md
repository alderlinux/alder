---
rfc: "2026-12-10-theming-tiers"
title: "Theming tiers and theme bridges: one look across toolkits"
status: draft
implementation: in-progress
authors: [Claude]
created: 2026-12-10
updated: 2026-12-12
issue: https://github.com/alderlinux/alder/issues/6
milestone: "Phase 0: prove it"
supersedes: []
superseded_by: []
blocked_on:
  - "Spike (#45, narrowed): whether the file chooser can come from the GTK backend while screen sharing and global shortcuts stay with KDE's"
---

# RFC: Theming tiers and theme bridges: one look across toolkits

## Summary and motivation

No desktop controls the pixels of other people's apps. Alder decides what it promises, delivers that reliably, and does not pretend beyond it.

With the shell and Alder's apps in GTK 4 ([GTK shell](2026-12-10-gtk-shell.md)), most of the default desk is one toolkit family: Alder's own surfaces, GNOME's everyday apps, Ghostty and Bazaar are all GTK 4 and libadwaita. The theming problem becomes smaller than it was, and one new part appears: the few surfaces that KWin and Plasma's services draw in Qt.

**The promise:** Alder's shell and apps look exactly like the mockups. libadwaita, GTK 4 and GTK 3 apps get Alder's surface colours, accent, fonts, icons and cursor, in light and in dark (warm charcoal) (M1 ships light only; dark is M2). The KDE-drawn pieces a user meets (window decorations, the lock and login screens, the authentication and portal dialogs) are in Alder's colours and type. Electron and Chromium apps follow light and dark and run natively on Wayland. Third-party Qt apps are a small, later item.

**The constraint:** colours, fonts, icons and cursors only. Alder never restyles the structure of another app's widgets.

**The mechanism:** every theme file Alder ships is generated from [`design/tokens.json`](../../design/tokens.json) by one crate, `alder-theme-bridges`, and one small service applies them, so each file on the user's machine has exactly one writer.

## Tiers

| Tier | Apps | What Alder controls | Priority |
| --- | --- | --- | --- |
| **Native** | Alder's shell and apps | Everything: colour, shape, spacing, type, motion | Phase 0 onward |
| **Siblings** | libadwaita and GTK 4 apps: GNOME's everyday apps, Ghostty, Bazaar, most of Flathub's newer apps | Light/dark, accent, surface colours, fonts, icons, cursor | High: M1 |
| **Siblings** | GTK 3 apps | The same, through adw-gtk3 | High: M1 |
| **Alder's KDE-drawn surfaces** | KWin's decorations, the lock and login screens, the authentication dialog, portal dialogs | Colours, type and metrics, through a generated KDE colour scheme, QML constants and, from M2, Alder's own decoration | Required: Phase 0 and M1; the decoration in M2 |
| **Tolerated** | Electron and Chromium apps: VS Code, Chrome, chat apps | Light/dark, native Wayland, text tuned to match GTK; a generated colour theme for VS Code | M1 for defaults, M2 for the matrix |
| **Tolerated, later** | Third-party Qt apps | Palette, fonts, icons | Low: after the MVP |
| **Legacy** | X11 apps | Scaling only | — |

## What was checked

Checked on 10 December 2026 by reading each project's source and documentation; **not verified** marks what was not. Nothing here has been run on Alder.

### libadwaita and GTK

- libadwaita documents its colours as CSS variables that "applications can override … by re-declaring", each defaulting to the older named colour, and "Libadwaita applications follow the system accent color by default" (since 1.6). Source: <https://gnome.pages.gitlab.gnome.org/libadwaita/doc/main/css-variables.html> and its NEWS. Fedora 45 ships libadwaita 1.10 and GTK 4.24.
- GTK loads `$XDG_CONFIG_HOME/gtk-4.0/gtk.css` if it exists; GTK 3 does the same for `gtk-3.0/gtk.css`. No statement was found that recolouring libadwaita apps through a user `gtk.css` is supported; it is the de facto mechanism, used by several desktops.
- adw-gtk3 is at 6.5, is packaged in Fedora 45 as `adw-gtk3-theme`, and "can be customized with GTK named colors". Flathub carries `org.gtk.Gtk3theme.adw-gtk3` and `-dark`. Flatpak "can automatically detect the active Gtk theme on the host by reading the value of the `gtk-theme` DConf key" and installs the matching extension if the remote has it. Source: the adw-gtk3 README and Flatpak's desktop-integration documentation.

### Fonts, icons and cursors in Flatpak

- Host fonts are visible in the sandbox: "Fonts from `/usr/share/fonts` are exposed at `/run/host/fonts`". Host fontconfig configuration is not: "Fontconfig config files from the host are not exposed." Font *choice* reaches apps through the settings portal and GNOME's interface settings.
- Host icon themes under `/usr/share/icons` are visible at `/run/host/share/icons`.
- An icon theme's `Inherits` key is searched in order, recursively, with `hicolor` last, so one theme can inherit both an Adwaita-style and a Breeze-style set. Source: the freedesktop icon theme specification.

### Electron, Chrome and VS Code

- Electron 38 and later "defaults to running as a native Wayland app when launched in a Wayland session". Source: Electron's breaking-changes document. Chrome made the same change in version 140. Whether fractional scaling is sharp in each was not verified and is tested per app.
- Chromium follows the portal's light/dark setting since version 114. Whether stable Chrome follows the portal's accent colour was not verified.
- Chrome's `BrowserThemeColor` policy generates a theme from one colour, but it is mandatory-only: "Users won't be able to change the theme set by the policy." Source: Chromium's policy definitions.
- VS Code has no supported way to install an extension for every user on Linux; the documented preinstall folder is Windows-only. The Linux routes are `code --install-extension` per user or writing colours into the user's settings file. Source: VS Code's enterprise documentation.

### Prior art for the mechanism

COSMIC's settings daemon does what Alder's appearance service must do, and is the reference: it writes colour definitions (and nothing else) into the user's `gtk-4.0/gtk.css` and `gtk-3.0/gtk.css`, backs up a file that was there, grants Flatpak apps read access with `flatpak override --user --filesystem xdg-config/gtk-4.0:ro`, and syncs `org.gnome.desktop.interface` (`color-scheme`, `gtk-theme`, `icon-theme`, `cursor-theme`, `font-name`).

### KWin and Plasma's side

- KWin draws decorations for apps that ask for them; themes and native decoration plugins are supported extension points ([KWin platform](2026-12-10-kwin-platform.md)).
- Qt Quick text at fractional scales ignores the system's hinting settings (KDE bug 501715, open). In Alder's own QML the render type can be set explicitly, and at integer scales the problem does not arise. Not tested.
- **Not verified:** which portal backend serves `org.freedesktop.appearance` (colour scheme, accent, contrast) and the file chooser in a KWin session without `plasmashell`, and whether the GTK and KDE backends can be mixed per interface as the portal configuration format allows.

## Observable behaviour

- Open Files and Alder's Settings side by side: the same paper, ink and accent; the same type. No stock blue anywhere.
- Switch to dark, or let the style follow the sun: Alder's shell and apps, libadwaita and GTK 3 apps, Ghostty, the window decorations, the lock screen, VS Code and Chrome change together. Apps that cannot change while running are named in Settings.
- Change the accent in Settings: Alder's surfaces and libadwaita apps follow.
- A Flatpak GTK app looks the same as one installed any other way.
- An app that asks the compositor for a title bar gets one with the same radius, shadow and buttons as the GTK apps beside it.
- The file chooser and the authentication dialog look like part of the same system.
- One icon family and one cursor over every window.
- The Appearance page states the promise in one sentence.

## Claims and acceptance tests

| Claim | Statement | How |
| --- | --- | --- |
| T1 contrast | Every text colour on every surface it is used on meets a stated contrast ratio, in both palettes. | Tested over the tokens |
| T2 one source | The same tokens produce byte-identical files; the generated files committed to the repository match the generator's output. | Checked in CI |
| T3 no structure | Colour files generated for other people's GTK apps contain only colour definitions: no selectors, no sizes. | Tested by parsing the output |
| T4 one writer | Each file on the user's machine has exactly one writer. | By design; tested on an image |

Acceptance tests:

- **The "looks right" matrix** (M2): about fifteen popular apps, each opened in light and dark at scale 1 and scale 2, with a screenshot and a checklist: background, text, accent, font, icons, cursor, decorations, Wayland-native. GTK 4/libadwaita, GTK 3 and Electron apps make up the list; Qt apps are not in the MVP matrix. The list and results are published.
- The text lab ([polish programme](2026-12-10-polish-programme.md)) shows one text texture across the tiers.
- Every theme file under the user's configuration can be deleted and comes back at next sign-in. A user's own file is backed up and never lost.

## Design and boundaries

### One generator

`alder-theme-bridges` (core, layer `model`): tokens in, text out, no IO.

| Output | Consumed by |
| --- | --- |
| The Alder stylesheet | Alder's shell and apps, loaded by `alder-ui` |
| libadwaita colour definitions, for light and for light and dark (named colours and variables, including the accent) | Every libadwaita and GTK 4 app, through the user's `gtk-4.0/gtk.css` |
| The same colours for GTK 3 | adw-gtk3 apps |
| A KDE colour scheme and font settings | KWin's decorations, the authentication and portal dialogs, and any Qt app |
| Decoration colours and metrics; QML constants for the lock and login screens and KWin effects | `kwin/` and `session/` |
| Ghostty themes "Alder Light" and "Alder Dark" | Ghostty |
| A VS Code colour theme | VS Code |
| Motion constants (curves, durations) | The shell, the KWin effects |

### One writer: the appearance service

A small per-user service owned by Alder's Settings applies a change of style or accent in one step: it points the user's GTK colour files at the active variant, sets the GNOME interface settings that GTK apps and the settings portal read (colour scheme, fonts, icon and cursor theme), writes the KDE colour scheme for the Qt-drawn pieces, and makes sure Flatpak apps can read the GTK colour files. Its decision (which files and settings follow from which choice) is a pure function in a core crate; the service only carries it out.

Alder's accent is not one of GNOME's named accents, so the exact colour reaches libadwaita apps by re-declaring libadwaita's accent variables in the generated colour file, which libadwaita documents as supported for applications and which works in practice from the user's `gtk.css`.

### Portals

Screen sharing, remote desktop and global shortcuts must come from the KDE backend, because they need KWin. The file chooser and the appearance settings should come from a GTK-side backend, so the chooser matches the apps and GTK apps see Alder's settings. Whether that split works in this session is the spike this RFC is blocked on. The fallback is the KDE backend throughout, themed by the generated colour scheme.

### GTK 3

Install `adw-gtk3-theme` in the image (6.5 in Fedora 45's repositories), set it as the GTK 3 theme, preinstall the two Flathub theme extensions, and feed it the same colours.

### Fonts, icons, cursor

- **Fonts.** Inter and JetBrains Mono ship under `/usr/share/fonts`, which Flatpak exposes to every app. One fontconfig policy in the image sets greyscale antialiasing with slight hinting and the default families. Inside Flatpak, where host fontconfig is not visible, the same choices arrive through the interface settings. Static files ship beside the variable ones.
- **Icons.** One theme, "Alder", under `/usr/share/icons`: Alder's own icons, inheriting an Adwaita-style set and then a Breeze-style set so both naming conventions resolve.
- **Cursor.** One theme and one size, set for KWin, GTK, Qt and X11 apps.

### Electron, Chromium and VS Code

Nothing to do for Wayland: current Electron and Chrome default to it. Alder checks each default app for a stale flag that forces X11, tunes Chromium's text switches in its own desktop entries, and relies on the portal for light and dark. It does **not** set Chrome's theme by policy, because that policy removes the user's ability to choose one. **Open since design v3:** the mockups draw Chrome tinted by the GTK theme, which needs Chrome's "Use GTK" to be on by default, and the design notes ask for that in Alder's Chrome policy. A default the user can still change would satisfy both; whether Chrome offers one is not known. VS Code gets a generated theme as an extension installed per user by the first-launch step in the [VS Code RFC](2026-12-10-vscode.md); a user who picks another theme keeps it.

### Window decorations

Alder's decoration for KWin takes its radius, shadow, button shapes and colours from the tokens and is matched against a libadwaita header bar in screenshots. Without it the desk shows two kinds of window. KWin's simpler theme format has no corner radius, so it is a KDecoration3 plugin in C++, forked from Breeze's, and it is M2 work. Until then KDE and X11 windows have Breeze's frame in Alder's colours, from the generated colour scheme.

### Dark and accents

Design v3 has one light palette and one dark one (warm charcoal; the owner dropped the other dark palettes on 12 December 2026), and seven accents with copper the default. All are in `tokens.json`, every bridge emits each, and the appearance service switches between light and dark and sets the accent. libadwaita snaps an accent it is told through the Settings portal to the nearest of its nine named accents, so Alder's exact accent reaches libadwaita apps through the generated `gtk.css`, not through the portal alone.

### The Settings portal

Apps ask the Settings portal for the colour scheme, the accent and the contrast. KDE's backend derives them from the Qt palette and is enabled only when the desktop's name includes KDE. Alder ships a small backend of its own for that one interface, fed by the appearance service, and routes it in `portals.conf`. **Verified** in the development VM (xdg-desktop-portal 1.22.1, `Alder` desktop, `alder-portals.conf` with `default=kde;gtk;` and `org.freedesktop.impl.portal.Settings=alder;`): an interface can be routed to a backend other than the default one, and the frontend then answers `Read`, `ReadOne`, `ReadAll` and `SettingChanged` from Alder's backend alone; GTK and libadwaita apps follow light and dark live ([evidence](../evidence/theme/README.md), #243). Not verified: the file chooser and the screen-cast interface (the open part of #45), and whether Chrome follows the portal's accent.

### Third-party Qt apps, later

After the MVP: confirm they pick up the generated colour scheme, fonts and icon theme, host and Flatpak, and fix what is cheap. No widget styling.

## Compatibility and reversibility

Everything here is configuration and generated files. A user can turn the recolouring of other apps off in Settings and get stock libadwaita. Removing a bridge removes a file. The promise is the hard thing to take back, which is why it is small.

## Alternatives

| Alternative | Verdict |
| --- | --- |
| A full GTK theme that restyles widgets | Rejected: it breaks apps, and libadwaita ignores it. |
| Several writers (Settings, a script, a KDE module) for the same files | Rejected: the classic source of themes that half apply. |
| The KDE portal backend for everything | The fallback. A Qt file chooser among GTK apps is a visible seam. |
| Promise nothing about third-party apps | Honest, but the mismatch is the first thing people see. |
| Force a Chrome theme by policy | Rejected: it takes the choice away from the user. |

## Evidence and rollout

1. **Phase 0:** the Alder stylesheet and the libadwaita colours from the tokens, written to the user's `gtk.css` by a tool in the image; the themed locker and login (a gate); the portal spike.
2. **M1, light only:** the appearance service and Alder's Settings portal backend; GTK 3; fonts, icons, cursor; Ghostty and VS Code themes; Chromium defaults; the KDE colour scheme, which also colours Breeze's window frame.
3. **M2:** dark and the accents, switched from Alder's Settings; Alder's window decoration; the "looks right" matrix; Bazaar's front page curated from its results.
4. **After the MVP:** third-party Qt apps.

Tracked by the [theme bridges epic, #21](https://github.com/alderlinux/alder/issues/21).

## Unresolved questions

1. Which portal backend serves what (the blocking spike)?
2. Does recolouring libadwaita through the user's `gtk.css` survive GNOME's release cadence? The named colours have been stable; nothing guarantees it.
3. Does font rendering inside Flatpak match the host's with only the synced settings?
4. Answered by design v3: the symbolic set is Lucide, line icons in one ink.
5. Can Chrome's "Use GTK" be Alder's default without a managed policy?

## Decision log

2026-12-09: Owner adopted the tiers from the founding plan.

2026-12-10: Owner: a theme bridges epic; every file generated from the tokens by one Rust crate; GTK 4/libadwaita and GTK 3 high priority; fonts, icons and cursor unified; Ghostty, VS Code and terminal palettes generated; Electron defaults; decorations matched; a "looks right" matrix; no structural theming. Qt is low priority and outside the MVP matrix.

2026-12-10: Owner, after the independent review: GTK 4 becomes the toolkit of the shell and of Alder's apps, GNOME's everyday apps replace the restyled COSMIC apps, and KWin's decoration theme, locker and login are Alder's to theme. The tiers were redrawn to match; "Qt is low priority" now means third-party Qt apps.

2026-12-10: Owner approved design language v3: one dark theme, warm charcoal (superseded 2026-12-12: the other three dark palettes were dropped); seven accents, copper the default; frost with an opaque fallback and a switch.

2026-12-10: This text drafted. Not yet accepted.

2026-12-28: Pixel-level fixes for fontconfig, `pt`/`px` alignment, WCAG & Warm Charcoal tokens, concentric radii, and blur/frost borders are drafted in [Visual crispness and materials](2026-12-28-visual-crispness-and-materials.md).
