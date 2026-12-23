---
rfc: "2026-12-22-alder-settings"
title: "Alder Settings: one place, what it owns and what it only shows"
status: draft
implementation: in-progress
authors: [Alder-RFC]
created: 2026-12-22
updated: 2026-12-23
issue: https://github.com/alderlinux/alder/issues/1368
milestone: "Apps: Settings"
supersedes: []
superseded_by: []
blocked_on:
  - "Owner: is a display arrangement the service's state (proposed) or a file of Alder's? (question 1)"
---

# RFC: Alder Settings: one place, what it owns and what it only shows

## Summary and motivation

Alder has one place for settings ([#283](https://github.com/alderlinux/alder/issues/283), owner, 11 December 2026). The app exists as a model with the Appearance page ([#412](https://github.com/alderlinux/alder/issues/412)); its window is in review ([#413](https://github.com/alderlinux/alder/issues/413)); fourteen page issues wait behind it. Settings is the only one of Alder's six apps with no RFC, and three questions are answered differently from issue to issue:

1. **Who owns a setting.** [Configuration is plain text](2026-12-12-config-in-dotfiles.md) covers "every setting Alder owns". It does not say which settings those are. A Wi-Fi password, a display arrangement and a paired headset are not Alder's, and a page that copied them into a TOML file would create a second source of truth.
2. **When KDE System Settings goes.** Today the gear, Welcome and every chevron in quick settings open a KDE module. Each of Alder's other apps entered the image through a replacement test in its RFC. Settings has none.
3. **The one decision Settings makes.** A display change that is not confirmed must undo itself. That is decision logic, and its claims come before its code.

Outside this RFC: what each page looks like (the mockups and their parity points decide that), the shape of the configuration files (the configuration RFC), Home backup (its own [RFC](2026-12-12-home-backup.md)) and the update machine (the [update model](2026-12-10-base-image-and-updates.md)).

## Observable behaviour

**For the user.** The gear in quick settings, "Settings" in the launcher, Welcome's "Make it yours" and every "… settings" action in the shell open the same window, at the right page. A page either is Alder's or says, in one row, "This page opens in KDE's settings" and opens it. There is no second settings app in the launcher. A change made anywhere else (a file edited by hand, `nmcli`, a headset that connects itself) shows on the page without reopening it.

**Three kinds of page.** The user does not need to know the difference, but they can see it: only the first kind has a file under `~/.config/alder/`.

| Kind | What the page is | Pages |
| --- | --- | --- |
| **Alder's own** | A view of a TOML area. Settings asks the service that owns the area to edit the file; what KDE, KWin and GTK read is derived from it. | Appearance, Desk & Taskbar, Notifications, Windows & Workspaces, Keyboard, Mouse & Touchpad, Backup, what Power does on idle and lid |
| **The system's** | A client of the service that owns the state. Nothing is copied into a file of Alder's. | Network (NetworkManager), Bluetooth (BlueZ), Sound (WirePlumber), Displays (KScreen), Printers (CUPS), Power mode (power-profiles-daemon), Firmware (fwupd), Sharing (Samba usershares, the firewall zone), Accounts, System Updates (`alder-update`), date, time and region (systemd) |
| **A freedesktop file** | A view of a file that is already plain text and already standard. | Default apps (`mimeapps.list`), startup apps (`~/.config/autostart`) |

**A display change.** Changing scale, resolution, refresh or arrangement applies at once and shows "Keep these display settings?" with a countdown of 15 seconds. Keep keeps. Revert, Escape, closing the window, or the countdown ending puts back exactly what was there. A second change while the question is open is refused.

**What is refused.** A value the owning service rejects is shown as rejected, with the service's reason, and the page shows what the service has, not what was asked for.

## Claims and acceptance tests

Decision logic lives in `alder-settings-model` (core). ST1 exists; ST2 to ST6 are new.

| Claim | Statement | How |
| --- | --- | --- |
| ST1 `shows_the_file` | Already in [verification.md](../verification.md): the Appearance page shows the last configuration the store reported. | Property-tested |
| ST2 `every_page_has_a_home` | Every `Page` is exactly one of: written, mapped to a KDE module that the image check finds installed, or absent from the sidebar. | Tested over the enum; the image check closes the loop |
| ST3 `shows_the_service` | For a system page, after any interleaving of requests, answers and change signals, the page shows the last state the service reported, and nothing stays pending once every request is answered. | Property-tested against each port's fake, as ST1 is |
| ST4 `unconfirmed_reverts` | `displays::step`: from `Asking(previous, _)`, every event other than `Keep` leads to a command that restores `previous`, and `Tick` reaches zero in a bounded number of steps. | Property-tested with a mutant that drops the timer; a candidate for proof once the kernel exists ([#77](https://github.com/alderlinux/alder/issues/77)) |
| ST5 `revert_is_exact` | The configuration restored by a revert equals the one captured before the change, field for field. | Property-tested |
| ST6 `one_question` | While a display question is open no second change is applied. | Property-tested |

Assumed, not proved: that KScreen applies what it is asked to and reports what is applied; that NetworkManager, BlueZ and the others send their change signals.

### The replacement test

KDE System Settings stops being what Alder opens, and later leaves the image, in two steps. Each row is an action and what must be observed, on the installed image in the dev VM (and where marked **M**, on the owner's machine).

**Step 1: the gear opens Alder Settings.** Needs rows 1 to 6.

| # | Action | Observed |
| --- | --- | --- |
| 1 | Press the gear in quick settings; choose Settings in the launcher; press "Make it yours" in Welcome | The same Alder window each time, at Appearance; `systemsettings` is not in the launcher and not pinned |
| 2 | Each chevron in quick settings (network, Bluetooth, sound, power, night light, notifications) | Alder Settings at that page, or the fallback row for it |
| 3 | Change style, accent and frost | The desk follows at once; `appearance.toml` holds the value; a hand edit of the file moves the control |
| 4 | Open every page in the sidebar | Each is written or shows the fallback row, and the row opens the KDE module it names |
| 5 | Break `appearance.toml` by hand | The page shows the state of `13g`; nothing on the desk changes |
| 6 | About | The version of `os-release`, the processor, memory and disk |

**Step 2: KDE System Settings leaves the image** ([#213](https://github.com/alderlinux/alder/issues/213)). Needs rows 7 to 14 as well, and an empty fallback list.

| # | Action | Observed |
| --- | --- | --- |
| 7 | Join a Wi-Fi network with a password; forget it | Connected; gone; the same from `nmcli` shows on the page |
| 8 | Pair a headset, connect, remove (**M**) | As `13m` to `13p` |
| 9 | Choose the output and the microphone; change the volume from another app | Sound moves; the page follows |
| 10 | Change scale; do nothing | The old scale is back after the countdown (ST4, ST5) |
| 11 | Arrange two displays (**M**) | Applied; kept across a restart |
| 12 | Add a printer that did not appear by itself; print a test page | As `13r` to `13t` |
| 13 | Add a keyboard layout and switch to it; change the touchpad's scroll direction | Applies live; the TOML area holds it |
| 14 | Set the default browser and a startup app | `mimeapps.list` and `autostart` change, and nothing else |

## Design and boundaries

**Crates.** `apps/settings/model` (`alder-settings-model`, core, ring 1): one module per page, a port per owning service with an in-memory fake, and `displays::step`. `apps/settings/app` (edge, ring 4): the window and the adapters. No page links a KDE library.

**Alder's own pages** go through what exists: `alder-config` for reading and validation, and the appearance service (`dev.alderlinux.Appearance1`) as the one writer of `appearance`, `desk` and `input` and of the files derived from them (`kwinrc`, `kcminputrc`, `kxkbrc`, `kdeglobals`, GTK's `settings.ini`; the table is `alder-appearance-core::derived()`). Settings never writes a derived file. A page that needs a new key adds it to the area's schema in the same change.

**The system's pages** talk to the owning service over D-Bus through `alder-system`, which already holds the clients quick settings uses (NetworkManager, BlueZ, UPower, WirePlumber). Quick settings and Settings share those adapters and their ports; neither has a second client. Privilege is the service's own polkit action; `dev.alderlinux.Admin1` is not used for settings.

**Displays** use KScreen's D-Bus interface for reading and applying a configuration, and KScreen keeps storing it per set of connected outputs. The countdown is Alder's (`displays::step`); KScreen's own confirmation dialog is not shown.

**The fallback.** The mapping from page to KDE module is data in the model (ST2). A fallback row runs `kcmshell6 <module>`, which is one entry under `[spawn]` in `rings.toml` for `apps/settings/app` with this reason. The image check fails when a mapped module is not installed.

**The door.** Other apps open a page through `alder_apps::door` ([#481](https://github.com/alderlinux/alder/issues/481)). After step 1, `alder-quick-settings`, `alder-launcher` and Welcome name pages, not `kcm_*` modules.

**Undrawn pages are drawn first.** Network, Sound, Displays and Power have no mockup ([#1364](https://github.com/alderlinux/alder/issues/1364)); Keyboard, Mouse & Touchpad, Desk & Taskbar, Notifications, Windows & Workspaces, Apps, Accounts and Privacy & Security have none either and stay fallback rows until drawn.

**Order.** For the owner's machine: Appearance, About and the fallbacks, the door (step 1); then Displays, Sound, Network and Bluetooth, which are touched in the first week; then System Updates and Backup; then Printers, Power, Keyboard and the rest.

## Compatibility and reversibility

Nothing stored changes for Alder's own pages: the areas and their derived files exist and are followed live. For the system's pages nothing is stored by Alder at all, which is the point: removing a page, or going back to the KDE module, loses nothing.

Costly to undo: classifying a setting as Alder's own. Once a TOML key exists and users have edited it, moving the setting to "the system's" means a migration and a key that must keep being read. The table above therefore puts a setting with a capable owner under that owner. Step 2 is cheap to undo (put the package back); step 1 is one desktop file and three callers.

A rollback to an older image finds newer keys in the user's TOML files; `alder-config` reports an unknown key as a note and uses the rest (`crates/alder-config/src/conformance.rs`, "unknown keys and earlier names").

## Alternatives

- **Keep KDE System Settings, themed** ([#149](https://github.com/alderlinux/alder/issues/149)). It works today and costs nothing. It is a Qt window in Breeze's layout on a GTK desk, shows modules for parts of Plasma that are not running, and is the one KDE surface the user meets every week. Kept as the fallback, not the product.
- **Everything in TOML, derived downward**, including networks and displays. One mechanism, and everything could be kept in version control. It makes Alder the second owner of state that NetworkManager and KScreen already persist, and a hand-edited file could describe a display that is not connected. Rejected for state that depends on what is plugged in.
- **Embed KDE's modules in Alder's window.** KCMs are QML and Qt Widgets; hosting them in GTK needs a compositor trick and still shows Breeze controls.
- **GNOME Settings.** It expects GNOME Shell and mutter for displays, and its own settings daemon.

What would change the choice: KScreen's D-Bus interface proving unstable across Plasma releases (then the display page uses the `kde-output-management` Wayland protocol, behind the same port).

## Evidence and rollout

Checked by reading this repository at `6c8e05d`: the sidebar's twenty pages (`apps/settings/model/src/pages.rs`); ST1 (`docs/verification.md`); the appearance service as the one writer and the derived-file table (`docs/engineering.md`); the six `kcm_*` modules quick settings opens (`crates/alder-quick-settings/src/ui.rs`); the four areas with defaults under `image/rootfs/usr/share/alder/defaults/`. **Not verified:** the exact D-Bus interface KScreen offers on the Plasma release in the image and whether it can apply without showing its own dialog (the first task of [#421](https://github.com/alderlinux/alder/issues/421) is to probe it); that `kcmshell6` opens each mapped module in Alder's session (row 4 checks it).

Steps, each independently safe:

1. The window and Appearance from fixtures ([#413](https://github.com/alderlinux/alder/issues/413)), live ([#414](https://github.com/alderlinux/alder/issues/414)); About and the fallback rows ([#415](https://github.com/alderlinux/alder/issues/415)); the door ([#481](https://github.com/alderlinux/alder/issues/481)).
2. Step 1 of the replacement test: the gear, the launcher, Welcome and the chevrons open Alder Settings; `systemsettings` is hidden.
3. The drawings ([#1364](https://github.com/alderlinux/alder/issues/1364)), then Displays, Sound, Network, Bluetooth, Power ([#416](https://github.com/alderlinux/alder/issues/416) to [#421](https://github.com/alderlinux/alder/issues/421)).
4. System Updates ([#1365](https://github.com/alderlinux/alder/issues/1365), [#1366](https://github.com/alderlinux/alder/issues/1366)) and Backup ([#572](https://github.com/alderlinux/alder/issues/572), [#574](https://github.com/alderlinux/alder/issues/574)).
5. The remaining pages, then step 2 ([#213](https://github.com/alderlinux/alder/issues/213)).

**As built, 23 December 2026.** This draft is not accepted; work proceeded on it as [#1368](https://github.com/alderlinux/alder/issues/1368) records.

- Rollout step 1 is on `main`: the window and Appearance, live ([#413](https://github.com/alderlinux/alder/issues/413), [#414](https://github.com/alderlinux/alder/issues/414)), About and the fallback rows ([#415](https://github.com/alderlinux/alder/issues/415)), the door ([#481](https://github.com/alderlinux/alder/issues/481)).
- Rollout step 2, the replacement test's step 1, is built and held: Settings in the image with the gear, the launcher, Welcome and the chevrons opening it ([#1403](https://github.com/alderlinux/alder/issues/1403), a draft pull request). It is not merged, because it is this RFC's replacement test and the RFC is a draft. On `main` the image still ships only KDE System Settings, and the sentence in the summary ("today the gear ... open a KDE module") is still true.
- Of rollout step 3: the drawings ([#1364](https://github.com/alderlinux/alder/issues/1364)), Sound ([#416](https://github.com/alderlinux/alder/issues/416)) and Power ([#418](https://github.com/alderlinux/alder/issues/418)) are on `main`; Network is in review, Bluetooth and Displays are finished on branches ([#417](https://github.com/alderlinux/alder/issues/417), [#421](https://github.com/alderlinux/alder/issues/421)). Bluetooth ran against a mock BlueZ only ([#1456](https://github.com/alderlinux/alder/issues/1456)).
- **Displays was built on the proposed answer to question 1** (the arrangement is KScreen's state), although the tracking issue asked for it to wait. It is unmerged; a different answer means reworking that page's storage, not the countdown.
- One page was added that the sidebar does not list: night light, a fallback row over KDE's module, so that its chevron has somewhere to go ([#1450](https://github.com/alderlinux/alder/issues/1450)). Where night light finally lives is an owner question there. The pages Alder has not written say what to use meanwhile ([#1468](https://github.com/alderlinux/alder/issues/1468)).

## Unresolved questions

1. **Owner:** is a display arrangement the service's state (proposed: KScreen stores it per set of outputs) or a file of Alder's that a user can keep in version control? The proposal follows the rule above; the cost is that `~/.config/alder` does not describe the displays.
2. Do idle and lid behaviour belong in a new `power` area (proposed) with PowerDevil's file derived from it, or stay PowerDevil's until a page needs them?
3. Is 15 seconds the right countdown? It is a proposal with no measurement behind it.
4. Does step 1 wait for Displays, so that the first thing a new user changes is not a fallback row? Proposed: no; the fallback works and the gear should open Alder's window as soon as rows 1 to 6 pass.

## Decision log

2026-12-11: Owner: Alder has a single place for settings ([#283](https://github.com/alderlinux/alder/issues/283)).

2026-12-12: Owner: Alder owns Settings as one of six apps; configuration is plain text.

2026-12-22: This text drafted in a grooming pass. Not accepted. Work proceeds on it provisionally, as recorded in [#1368](https://github.com/alderlinux/alder/issues/1368).

2026-12-23: As-built notes added. Still a draft: the step that makes Alder's Settings what the desk opens waits for the owner.
