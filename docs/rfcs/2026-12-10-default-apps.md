---
rfc: "2026-12-10-default-apps"
title: "Default apps: packaging and first-session choices"
status: draft
implementation: partial
authors: [Claude]
created: 2026-12-10
updated: 2026-12-18
issue: https://github.com/alderlinux/alder/issues/7
milestone: "M1: alpha, the author lives in it"
supersedes: []
superseded_by: []
blocked_on:
  - "Owner: KDE fallback modules and first-run application policy"
---

# RFC: Default apps: packaging and first-session choices

## Summary and motivation

The accepted [app architecture](2026-12-11-monorepo-and-app-architecture.md) changed the original proposal. Alder owns Groves, Files, Terminal, Editor, Monitor and Settings. No stand-ins for the first four desktop replacement tests: an absent app is a gap, not a reason to register a broken handler. KDE System Settings is still the hardware fallback.

Bazaar is the store, [Chrome](2026-12-10-default-browser.md) and [VS Code](2026-12-10-vscode.md) are separate first-run proposals, and development happens in Groves. No Homebrew. This draft does not settle redistribution or consent policy.

## The rule for the image

1. **The image holds what the desktop cannot start or be repaired without**, and what must be the same version as the system: the platform, the shell, Settings, Files, the terminal, Welcome.
2. **Distinguish built-in tools from downloads.** The recipe includes native utilities for offline use; Flathub apps update on their own schedule. A preinstall request is not a working app before the download.
3. **Nothing that may not be redistributed is in the image or the installer.** Drivers, firmware and codecs whose licences allow redistribution are accepted, from RPM Fusion and negativo17 as well as Fedora. What may not be redistributed is installed on the user's machine, by the user's choice, from its vendor.
4. **Packages in the image come from Fedora.** An exception names its source and is recorded here.

## The default set

Targets and observed gaps, not a claim that the whole set ships.

| Role | App | Source | Delivery |
| --- | --- | --- | --- |
| Files | [Alder Files](2026-12-12-alder-files.md) | Alder | Pending #410 |
| Text editor | [Alder Editor](2026-12-12-alder-editor.md) | Alder | Pending #394 |
| Settings | Alder Settings (planned) | Alder; Fedora | KDE System Settings today |
| Terminal | [Alder Terminal](2026-12-12-alder-terminal.md) | Alder, GTK 4 and VTE | Pending #377 |
| System monitor | [Alder Monitor](2026-12-12-alder-monitor.md) | Alder | Pending #360 |
| **App store** | **Bazaar** | Flathub, verified | Preinstalled Flatpak |
| Development environments | Groves | Native Alder build | In the image; installed workflow still needs #150 |
| First run | Welcome | Alder | Yes |
| Browser | Google Chrome, or Firefox | Flathub, at first run | No |
| Code editor | Visual Studio Code | Flathub, at first run | No |
| Image viewer, document viewer, calculator | Loupe, Papers, GNOME Calculator | Fedora | In the image |
| Media player | Showtime | Flathub | Download |

Not started, and not installed where Fedora's packaging allows: Plasma's shell, panel, widgets and launcher. (The `plasmashell` program is part of Fedora's `plasma-workspace` package, which the session services need, so the file is on disk; Alder's session never starts it.) Not installed: KDE's applications (Dolphin, Konsole, Kate, Discover); GNOME Shell and anything that needs it; a browser. KWin and the Plasma services Alder needs are installed package by package, not through a desktop group ([KWin platform](2026-12-10-kwin-platform.md)). The earliest development image used the whole KDE desktop group. The [private release recipe](../../image/Containerfile) selects individual packages; the installed greeter still offers Plasma. The `distrobox` command is not installed: Groves does not need it.

## Ghostty

**Historical proposal only.** The owner withdrew this approach on 12 December ([#459](https://github.com/alderlinux/alder/pull/459)). Neither the build options nor the defaults in this section are current instructions.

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
- After its replacement test, “Open terminal” opens Alder Terminal, following the selected style.
- A preinstalled Flatpak the user removes stays removed.
- There is no `dnf`, no `brew`, and no software source on the host other than Flathub.

## Claims and acceptance tests

No kernel decision logic. Acceptance tests:

- Image check in CI: the listed removed packages are absent; no proprietary payload is present; every package comes from an allowed source.
- On a fresh install: the default handler for each role in the table is the listed app.
- The [Terminal replacement test](2026-12-12-alder-terminal.md#the-replacement-test) passes, including real grove entry. Exercise the installed handler, not just a development binary.
- Bazaar shows Alder's curated page, installs and removes an app, and updates apps in the background.
- Remove a preinstalled Flatpak, reboot, update the system: it is not reinstalled.

## Design and boundaries

- The package set is the `Containerfile`. The preinstalled Flatpak set is a directory of small files in `image/rootfs/usr/share/flatpak/preinstall.d/`. The Flathub remote ships as a file under `/usr/share/flatpak/remotes.d/`, not as state written into `/var` at build time.
- Bazaar's curated page is generated from the published "looks right" results plus an editorial list, so curation and theming evidence stay in step.
- Default handlers are a `mimeapps.list` in the image.
- Nothing here adds a crate, except a small generator if the curated page is derived from data.

## Compatibility and reversibility

A default app is a default: changing one is a change to a list, and existing users keep what they have. Replacing Bazaar would orphan nothing: apps are Flatpaks either way.

## Alternatives

Covered above per app. Also considered: shipping no everyday apps at all and letting Welcome offer them (leaner, but a first session without an image viewer feels unfinished); and Ptyxis as the terminal for its container integration (the current handoff belongs to Alder Terminal and Groves).

## Evidence and rollout

Tracked by the [default apps epic, #23](https://github.com/alderlinux/alder/issues/23). On 18 December the [offline VM](../evidence/first-boot/deployment.md) reached Welcome, Calculator and KDE Settings. The ordinary console found no Alder Terminal, Files or Editor. Filesystem associations, graphical playback, downloads and real grove entry still need installed tests. Review the full inventory, including firmware and third-party packages, before distributing anything ([#1117](https://github.com/alderlinux/alder/issues/1117)).

## Unresolved questions

1. Which of KDE's settings modules are needed as fallbacks, and how are they reached without putting KDE's System Settings on the desk?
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
