---
rfc: "2026-12-10-default-apps"
title: "Default apps: Ghostty, Bazaar and what goes in the image"
status: draft
implementation: not-started
authors: [Claude]
created: 2026-12-10
updated: 2026-12-10
issue: https://github.com/alderlinux/alder/issues/7
milestone: "M1: alpha, the author lives in it"
supersedes: []
superseded_by: []
blocked_on:
  - "Owner: how Ghostty enters the image (question 1)"
---

# RFC: Default apps: Ghostty, Bazaar and what goes in the image

## Summary and motivation

Alder writes no file manager, terminal, text editor, browser or app store. It chooses them, and the choice is part of the product. This RFC fixes the default set, where each app comes from, and the rule for what may be inside the image.

Decided by the owner: **Ghostty** is the terminal, **Bazaar** is the app store, Chrome is the browser and VS Code the editor as far as their licences allow ([browser](2026-12-10-default-browser.md), [VS Code](2026-12-10-vscode.md)), development happens in [Groves](2026-12-10-groves.md), GNOME's everyday apps fill the rest of the desk, and there is no Homebrew.

Two of those cannot simply be installed from Fedora: Ghostty is not packaged there, and Bazaar's Fedora package name belongs to a dead version-control tool. So the RFC also decides how each gets in.

## The rule for the image

1. **The image holds what the desktop cannot start or be repaired without**, and what must be the same version as the system: the platform, the shell, Settings, Files, the terminal, Welcome.
2. **Everything else graphical is a Flatpak from Flathub**, preinstalled where it is part of the default set, so it updates on its own schedule.
3. **Nothing proprietary or non-redistributable is in the image or the installer.** It is installed on the user's machine, by the user's choice, from its vendor.
4. **Packages in the image come from Fedora.** An exception names its source and is recorded here.

## The default set

| Role | App | Source | In the image? |
| --- | --- | --- | --- |
| Files | GNOME Files | Fedora | Yes |
| Text editor | GNOME Text Editor | Fedora | Yes |
| Settings | Alder's own Settings (GTK 4). KDE's settings modules stay installed as the fallback for hardware pages Alder has not written yet, off the default desk | Alder; Fedora | Yes |
| **Terminal** | **Ghostty** | Not in Fedora; see below | Yes |
| **App store** | **Bazaar** | Flathub, verified | Preinstalled Flatpak |
| Development environments | Groves | Flathub (`dev.alderlinux.Groves`) | Preinstalled Flatpak |
| First run | Welcome | Alder | Yes |
| Browser | Google Chrome, or Firefox | Flathub, at first run | No |
| Code editor | Visual Studio Code | Flathub, at first run | No |
| A short set of everyday apps (image viewer, document viewer, calculator, media player, system monitor) | GNOME's, chosen from the "looks right" matrix | Flathub | Preinstalled Flatpaks |

Not started, and not installed where Fedora's packaging allows: Plasma's shell, panel, widgets and launcher. (The `plasmashell` program is part of Fedora's `plasma-workspace` package, which the session services need, so the file is on disk; Alder's session never starts it.) Not installed: KDE's applications (Dolphin, Konsole, Kate, Discover); GNOME Shell and anything that needs it; a browser. KWin and the Plasma services Alder needs are installed package by package, not through a desktop group ([KWin platform](2026-12-10-kwin-platform.md)). **That is the image from M1 on.** The Phase 0 image installs Fedora's KDE desktop group whole, Plasma's shell, Dolphin and Konsole included: stock Plasma is the first thing Phase 0 proves and the fallback if Alder's session fails its gate, and it is the only form of the recipe that has been built and booted ([image notes](../../image/README.md)). The `distrobox` command is not installed: Groves does not need it.

## Ghostty

What was checked on 10 December 2026:

- Ghostty is MIT-licensed and governed by a non-profit ("Ghostty cannot be sold, pivoted, or shuttered on a whim"). The latest release is 1.4.0 of 27 October 2026. Source: the repository and <https://ghostty.org/docs/sponsor>.
- **It is not in Fedora's repositories.** Fedora's package search returns nothing for Fedora 44, 45 or Rawhide.
- **It is not on Flathub.** The Flathub API returns "App not found".
- Ghostty's own documentation lists community packages, "not official packages within the associated distributions", and warns that community binaries "carry a much higher risk": two COPR repositories, both with Fedora 45 builds, and the Terra repository. Source: <https://ghostty.org/docs/install/binary>.
- Building 1.4.0 needs GTK 4.18, libadwaita 1.7, Zig 0.17 and gtk4-layer-shell 1.0.4 or newer, per its release notes. Fedora 45 has GTK 4.24 and libadwaita 1.10. Whether Fedora 45 packages Zig 0.17 was not verified.
- Configuration is read from the user's configuration directory only; the source shows no system-wide path. Themes are found in the user's `themes` directory and then in `$PREFIX/share/ghostty/themes`. `theme = light:NAME,dark:NAME` follows the system's appearance. `ghostty -e <command>` runs a command. Source: Ghostty's configuration reference and `file_load.zig`.

### How Ghostty enters the image

| Option | For | Against |
| --- | --- | --- |
| **A. Build it in a stage of the `Containerfile`** from the release tarball, with a pinned Zig, checking the tarball's signature | Alder controls exactly what it ships; no third-party repository; the licence allows redistribution | Build time in CI; Alder tracks Ghostty releases itself |
| B. A COPR repository | One line | A community binary inside a signed OS image; the image's trust then includes that maintainer's account |
| C. Terra | One line; a maintained repository | Same trust question, for a whole repository |
| D. Work with Fedora to package it | The right long-term answer | Zig packaging in Fedora is the obstacle; not in Alder's hands |

**Proposed: A for the image, D in parallel.** A COPR is acceptable for Phase 0 experiments on an image that is never published as stable.

### Defaults

- Ghostty is the handler for "open a terminal" (the `xdg-terminal-exec` default and the launcher's terminal action).
- The themes "Alder Light" and "Alder Dark" are generated from the tokens and installed under `/usr/share/ghostty/themes` ([theming](2026-12-10-theming-tiers.md)).
- Because there is no system-wide configuration, a new user's configuration is seeded with a short file: the theme pair, the Alder monospace font, window padding, and an optional include of a file Groves manages for the default grove. The user's file is theirs from then on. Alder proposes a system-wide configuration path upstream so that defaults can change with an update.
- In a grove, `TERM=xterm-ghostty` needs a terminfo entry the grove does not have. Groves provides it when it creates a grove.

## Bazaar

What was checked on 10 December 2026:

- Bazaar is a Flatpak-centred app store written in C with GTK 4 and libadwaita, GPL-3.0-or-later, now developed at <https://gitlab.gnome.org/World/bazaar> (it moved there on 18 August 2026). Release 0.10.1 is dated 29 November 2026 and the last commit was the day before this check; it is pre-1.0 and active.
- `io.github.kolunmi.Bazaar` on Flathub is verified.
- It handles Flatpak apps and add-ons only. Nothing in its documentation mentions operating-system updates.
- **Its front page is data.** A main configuration file names curated-page files and blocklists. A curated page is a list of banners and sections, each a title and a list of application IDs, with localised titles; files are reloaded live. Blocklists hide apps in Bazaar only. Source: `docs/overview.md` in the repository.
- The Flathub build reads its configuration from the host's `/etc/bazaar`, which needs the Flatpak permission `filesystem=host-etc`.
- **Bluefin and Aurora preinstall the Flatpak**: a `preinstall.d` file, a user service that starts it in the background, an override granting `host-etc` put in place by a `tmpfiles.d` rule, and configuration under `/etc/bazaar`. **Bazzite installs an RPM** from Universal Blue's COPR with configuration under `/usr/share`. Source: the projectbluefin/common, ublue-os/aurora and ublue-os/bazzite repositories.
- Bazaar is not packaged in Fedora; the name `bazaar` there is a retired package for the old version-control system.
- Flatpak's preinstall feature ("Allow Flatpak apps that are conceptually part of the operating system to be preinstalled by dropping files into `preinstall.d` directories") is in the Flatpak 1.18 that Fedora 45 ships. Flatpak provides no systemd unit to run it; the distribution does. Source: Flatpak's NEWS and manual page, Fedora's spec file.

### Why Bazaar

| | Bazaar | GNOME Software or KDE Discover |
| --- | --- | --- |
| Scope | Flatpak only, which is exactly Alder's app model | Flatpak, and system packages and OS updates through their own back ends, which Alder does not offer through a store |
| Curated front page | Configured by the distributor with data files | Editorial content comes from upstream or from distribution metadata; not re-checked for this RFC |
| Toolkit | GTK 4 and libadwaita: a sibling of Alder's own apps, coloured by the same stylesheet | GTK 4 and libadwaita; Qt and Kirigami |
| Maintenance | A GNOME World project with frequent releases, shipped by Bluefin, Aurora and Bazzite; pre-1.0 | Mature, tied to their desktops' release cycles |

Bazaar wins on the thing Alder needs most from a store: a front page Alder curates, so that the first apps a user meets are ones that look right. System updates are `alder-update`'s job, not the store's.

### How Bazaar ships

**Proposed: the verified Flatpak, preinstalled**, as Bluefin and Aurora do.

- `/usr/share/flatpak/preinstall.d/` lists Bazaar and the rest of the preinstalled set.
- Alder provides the unit that runs `flatpak preinstall` after first boot, without delaying the desktop.
- Alder's curated page, blocklist and main configuration live in the image and are exposed where the Flatpak reads them; the `host-etc` permission is granted by an override the image installs.
- A user service starts Bazaar in the background so its search results and update checks are ready.

The alternative, an RPM built from source in the image, would put the store in step with the system instead of with Flathub, and avoid the `host-etc` permission. It is the fallback if the preinstall path proves fragile on first boot.

### Bazaar and Groves

Bazaar installs apps. Groves creates development environments. Bazaar's curated page may link to Groves ("Looking for compilers and command-line tools? Open Groves"), and command-line developer tools are kept off the front page.

## Observable behaviour

- First boot, online: within a few minutes of signing in, Bazaar and the everyday apps appear in the launcher. Welcome does not wait for them.
- First boot, offline: the image's own apps work; a quiet line in Welcome says the rest will arrive when the machine is online.
- Open Bazaar: the first page is Alder's, in Alder's colours, and every app on it has passed the "looks right" matrix.
- "Open terminal" anywhere opens Ghostty, in Alder's theme, following light and dark.
- A preinstalled Flatpak the user removes stays removed.
- There is no `dnf`, no `brew`, and no software source on the host other than Flathub.

## Claims and acceptance tests

No kernel decision logic. Acceptance tests:

- Image check in CI: the listed removed packages are absent; no proprietary payload is present; every package comes from an allowed source.
- On a fresh install: the default handler for each role in the table is the listed app.
- Ghostty opens in under a stated time, uses the Alder theme, switches with the system style, and opens a shell in a grove with working colours and keys.
- Bazaar shows Alder's curated page, installs and removes an app, and updates apps in the background.
- Remove a preinstalled Flatpak, reboot, update the system: it is not reinstalled.

## Design and boundaries

- The package set is the `Containerfile`. The preinstalled Flatpak set is a directory of small files in `image/rootfs/usr/share/flatpak/preinstall.d/`. The Flathub remote ships as a file under `/usr/share/flatpak/remotes.d/`, not as state written into `/var` at build time.
- Bazaar's curated page is generated from the published "looks right" results plus an editorial list, so curation and theming evidence stay in step.
- Default handlers are a `mimeapps.list` in the image.
- Nothing here adds a crate, except a small generator if the curated page is derived from data.

## Compatibility and reversibility

A default app is a default: changing one is a change to a list, and existing users keep what they have. Moving Ghostty from a build stage to a Fedora package later changes nothing a user sees. Replacing Bazaar would orphan nothing: apps are Flatpaks either way.

## Alternatives

Covered above per app. Also considered: shipping no everyday apps at all and letting Welcome offer them (leaner, but a first session without an image viewer feels unfinished); and Ptyxis as the terminal for its container integration (Groves provides that integration for Ghostty instead).

## Evidence and rollout

Tracked by the [default apps epic, #23](https://github.com/alderlinux/alder/issues/23). M1: Ghostty in the image and themed; Bazaar preinstalled with a first curated page; the preinstall unit. M2: the everyday set chosen from the matrix; the curated page generated; Welcome's browser and editor steps. Nothing here has been run on Alder.

## Unresolved questions

1. **Owner:** Ghostty from a build stage in the image (proposed), or from a COPR or Terra for speed?
6. Groves on Alder: its Flatpak, preinstalled (proposed: one build for every distribution), or built into the image?
7. Which of KDE's settings modules are needed as fallbacks, and how are they reached without putting KDE's System Settings on the desk?
2. The everyday set: which apps, and how few.
3. Can the installer ISO carry the preinstalled Flatpaks so an offline install is complete?
4. Does Bazaar's background service belong in Alder's session by default?
5. Does Alder's launcher show "install this app" results from Bazaar's search provider?

## Decision log

2026-12-09: Owner adopted Flatpak for every graphical app and no Alder-written file manager, terminal, editor or browser.

2026-12-10: Owner: Ghostty is the default terminal. Distrobox replaces Homebrew entirely; no brew on the host.

2026-12-10: Owner: Bazaar is the app store, with an Alder curated configuration and theming through the GTK 4 bridge. Groves covers development environments and Bazaar covers apps.

2026-12-10: Owner, after the independent review: GNOME's everyday apps replace the restyled COSMIC apps; Alder writes its own Settings; the defaults stay Ghostty, Chrome, VS Code and Bazaar. Groves is delivered as its Flatpak.

2026-12-10: This text drafted. Not yet accepted.

2026-12-11: Implemented (issues 138, 144). Ghostty is built in the image from its signed 1.4.0 tarball (option A; Zig 0.17.1 checked against ziglang.org's checksum, the tarball against Ghostty's minisign key). Bazaar, Chrome and VS Code are preinstalled Flatpaks: `/usr/share/flatpak/preinstall.d/alder.preinstall` and `alder-flatpak-preinstall.service`, which runs `flatpak preinstall` at first boot without delaying the login screen and retries every minute until the network is there. Baking the Flatpaks into the image was rejected: Chrome and VS Code are proprietary (rule 3), the apps would then update only with the OS, and an app the user removes would come back with every image. Bluefin and Aurora take the same route (a preinstall list plus a unit that runs it), as checked above. GNOME OS bakes its core GNOME apps into the image and sends everything else to Flathub; that is the split Alder follows (this last point is from memory, not rechecked). Groves is added to the list when it is on Flathub; it is not yet. Bazaar's curated front page and its `host-etc` override are still to do.

2026-12-12: Owner: Alder ships no Ghostty at all. Alder Terminal (GTK 4 and VTE, #297) is the only terminal, and the image has none until it ships. The `ghostty` build stage, the themes, the seeded configuration, the Ghostty desktop entries and the terminal shortcuts are removed. The default-grove logic (`groves default`, `/usr/libexec/alder-terminal`) stays for Alder Terminal (#367). The sections above are the record of the earlier decision.
