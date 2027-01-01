# Roadmap

![Roadmap: Groves first, then four phases](../design/diagrams/04-roadmap.svg)

Each phase ends in something a person can use, and each has an exit test: an action, and what must be observed. The phases are the founding plan. The [GitHub milestones](https://github.com/alderlinux/alder/milestones) are the order of work in front of them, rebuilt on 1 January 2027 ([below](#where-things-stand-and-what-is-next)); each milestone's description holds its exit test and pickup order. Durations are elapsed time for the team sizes in [scope and risks](scope-and-risks.md); they are estimates with no measurement behind them, not dates.

| Milestone | Where | Ends when |
| --- | --- | --- |
| [Groves 0.1](#groves-ships-first) | [`apps/groves`](../apps/groves) | [Working plan](#groves-01-working-test-plan): the native Alder test and the separate five-host portability check must both pass. The diagram's Flathub plan is parked. |
| [Phase 0: prove it](#phase-0-prove-it-6-to-8-weeks) | here | The five gates are answered, and the update drill passes. |
| [M1: alpha, the author lives in it](#m1-alpha-the-author-lives-in-it) | here | The author uses Alder as their only desktop for two weeks, on the first reference laptop. |
| [M2: public beta (MVP)](#m2-public-beta-the-mvp) | here | A stranger installs it on a reference machine and is still using it a week later; every budget is met on two machines. |
| [1.0: polish](#10-polish) | here | No known data-loss or lock-out bug; two Fedora rebases shipped on time. |

**Effort.** About 2 person-years to the MVP, and 6 to 9 to 1.0. Groves 0.1 is about 0.3 person-years, in parallel, starting now.

**Every milestone carries mockups of what it builds**, and the mockups are the contract: a milestone cannot close until its [design parity review](design-parity.md) is done. [Design language v3](../design/v3.md) was approved on 10 December 2026, and [milestones in pictures](../design/milestones.md) draws each milestone image by image, with the points that decide whether it was met. This page and that one must agree; where they differ, that one is the contract and this page is the bug.

**Every milestone carries polish work**, with budgets it can fail on reference hardware ([polish programme](rfcs/2026-12-10-polish-programme.md)).

## Where things stand, and what is next

**1 January 2027: the direction is settled.** On 31 December three RFCs proposed replacing KWin with the niri compositor and deleting most of Alder's apps. After two independent reviews the owner withdrew that and decided ([RFC](rfcs/2027-01-01-settled-direction.md)):

- KWin and Alder's GTK 4 shell stay: floating windows, the 52 px taskbar, design v3 and v4. niri is declined, and the question reopens only if KWin fails suspend, several monitors or the lock screen on the owner's own hardware.
- Alder owns the shell, the theme, Settings, Groves, Terminal, updates and Welcome. Alder Editor, Alder Monitor and the backup copying engine are cut from the image, in favour of GNOME Text Editor, a borrowed system monitor and rustic under Alder's own backup pages. They are parked with their history in a separate repository, not deleted, and looked at again after the first native install.
- Nautilus, themed, is the file manager for the first native install. Alder Files is frozen in the tree and out of the image until after M1.
- Five ideas are adopted on KWin: the palette, the shortcut guide, grove provenance from the process, a 15-second display revert and clipboard history without secrets.

The milestones were rebuilt that day. The old grouping is recorded in [#1569](https://github.com/alderlinux/alder/issues/1569), and [#1579](https://github.com/alderlinux/alder/issues/1579) says what to pick up first. Nothing has run on real hardware yet.

| Order | Milestone | Ends when |
| --- | --- | --- |
| 1 | [Cut and consolidate](https://github.com/alderlinux/alder/milestone/30) | The image builds without Alder Editor, Monitor, the backup service, the admin helper and Alder Files; text files, folders and the process list open in the borrowed apps under Alder's theme; a backup is made and restored from Alder's pages; the cut apps are in the parked repository with their history; `cargo xtask gate --full` passes. Proven in VMs. |
| 2 | [M1: native install on the owner's machine](https://github.com/alderlinux/alder/milestone/31) | An ISO built after the cuts installs on the owner's machine, and suspend, several monitors and the lock screen pass there ([#1576](https://github.com/alderlinux/alder/issues/1576)). This is where the compositor condition is answered. |
| 3 | [Palette, shortcut guide and the adopted ideas](https://github.com/alderlinux/alder/milestone/32) | The palette, the shortcut guide and the display question match their scenes (`23` to `25`), a window's grove comes from its process, and the clipboard keeps no secret. |
| 4 | [Living in it](https://github.com/alderlinux/alder/milestone/33) | Two weeks as the owner's only desktop, with a list of every time they wanted to leave ([#175](https://github.com/alderlinux/alder/issues/175)): Settings' pages, a working day in a grove, Terminal, the theme across other people's apps, and the papercuts. |
| parked | [Parked](https://github.com/alderlinux/alder/milestone/34) | Not scheduled: Alder Files, KWin's effects and the window decoration, what waits for users or equipment, and the rest of the founding plan's M2 and 1.0. |

Issues labelled `rfc`, `risk` or `tracking` span milestones and have none. The sections from [Phase 0](#phase-0-prove-it-6-to-8-weeks) onward are the founding plan as written in December 2026. Read them with three changes: where they say Alder's own Files, Editor or Monitor, read the borrowed apps; KWin's effects, the overview and the window decoration are parked, provisionally; and "the first reference laptop" is the owner's machine.

### Before the reset

**23 December 2026.** Two public ISOs exist, both pre-alpha. The first went out on 21 December ([receipt](evidence/first-boot/rc1-gate.md)): installed offline and encrypted, updated from the signed `:testing` image, refused an unsigned one and rolled back, all in VMs. The second, `testing-0ffdf5a601c6`, was published on 23 December by the owner's decision ([receipt](evidence/first-boot/second-iso-gate.md)): installed offline and encrypted, updated from the first ISO and onward to a newer signed build, rolled back, an unsigned image refused, again all in VMs. It carries what `main` gained in between: Alder's session chosen at the first sign-in, Alder's own icon set, a firewall that is on by default, system updates staged and Flatpak apps updated in the background, one keyring, screenshots, Open terminal on a grove, and the previous system in the boot menu. The rows its walk did not run on the published bytes are carried to the next gate ([#1276](https://github.com/alderlinux/alder/issues/1276)). **One row failed and is stated:** on a disk held to 25 IOPS the first start can freeze with "Failed to start up manager" ([#1495](https://github.com/alderlinux/alder/issues/1495), [#1496](https://github.com/alderlinux/alder/issues/1496)). Nothing has run on real hardware. Alder's own Files, Terminal, Editor and Groves are in the image; Settings is still KDE's: Alder's own is built but not in the image, which waits for the owner's decision on [its RFC](rfcs/2026-12-22-alder-settings.md); Monitor is not shipped.

On 20 December the owner said what Alder is for now: one person's machine and use, with others welcome to use it and report issues, and no hardware matrix. The phases below are the founding plan and keep their exit tests. The work in front of them was ordered as **outcomes the owner would notice**, each a milestone with a goal, exit criteria and a pickup order in its description ([one machine first](rfcs/2026-12-22-one-machine-first.md)). That idea stands; the milestones in the table below were the ones of 23 December and no longer exist under these names (the links are to [the old map](https://github.com/alderlinux/alder/issues/1569)).

| Order | Milestone | Ends when |
| --- | --- | --- |
| 1 | [Third ISO: what the walk and the owner's install found](https://github.com/alderlinux/alder/issues/1569) | The first start no longer freezes on a slow disk; the fixes finished while `main` was frozen for the second ISO are in; what the owner's own install shows is fixed or stated; the ISO updates from the first two and is published ([gate](https://github.com/alderlinux/alder/issues/1502)). Proven in VMs, and on the owner's machine wherever its report exists. |
| 2 | [M1: the author lives in it](https://github.com/alderlinux/alder/issues/1569) | The scripted test passes on the owner's machine, then two weeks as the only desktop ([#175](https://github.com/alderlinux/alder/issues/175)). Before that, in VMs: Wi-Fi, sleep, printing, screenshots, the way back from a bad update. |
| 3 | [Apps: Settings](https://github.com/alderlinux/alder/issues/1569) | The gear opens Alder's Settings, not KDE's: step 1 of the replacement test in the [Settings RFC](rfcs/2026-12-22-alder-settings.md). |
| 4 | [Apps: Groves](https://github.com/alderlinux/alder/issues/1569) | A working day in a grove, from the cards and from the command line: the native release test ([#533](https://github.com/alderlinux/alder/issues/533)) and one daily workflow ([#963](https://github.com/alderlinux/alder/issues/963)). |

Beside them: the [Second ISO](https://github.com/alderlinux/alder/milestone/23), [ISO 1](https://github.com/alderlinux/alder/milestone/17) and [Icons](https://github.com/alderlinux/alder/milestone/22) milestones are closed (remaining icon capture `#1306`/`#1300` lives in Third ISO); [Phase 0](https://github.com/alderlinux/alder/issues/1569) now holds only the gates, the gate review and the founding drafts, to be answered on the owner's machine; the `Apps:` queues for Foundation, Monitor, Terminal, Editor and Files run as [AGENTS.md](../AGENTS.md) describes; M2 and 1.0 are the horizon and are not scheduled; Later (now [Parked](https://github.com/alderlinux/alder/milestone/34)) holds what waits for users, equipment or hardware the owner's machine may not have. The order within the first milestone follows the owner's priorities: what the owner meets on their own computer, then solid infrastructure and proofs, then the rest. The ordered list of what to pick up next, in lanes that do not touch the same files, is [#1536](https://github.com/alderlinux/alder/issues/1536) (replacing `#1504`), replaced by a new issue whenever it goes stale.

## Groves ships first

Groves, the app for development environments, can be built and tested without Alder's shell or image. It ships with Alder: the [image recipe](../image/Containerfile) installs it natively as `/usr/bin/groves`. The owner parked Flathub distribution on 11 December 2026 ([#514](https://github.com/alderlinux/alder/issues/514)).

- **Groves 0.1:** create a grove from the curated list or any image, open it in Alder Terminal once it ships, see the seven states, update, delete, adopt existing Distrobox boxes, and get plain diagnosis screens when Podman is missing or misconfigured.
- **Groves 1.0:** export apps to the host, open VS Code attached, Alder's own fast init for the curated images, reset and recovery, limits, translations, an accessibility pass. Images: [`08-groves`](../design/mockups/08-groves.png), [`08b-grove-detail`](../design/mockups/08b-grove-detail.png), [`08c-grove-create`](../design/mockups/08c-grove-create.png), [`08h-groves-states`](../design/mockups/08h-groves-states.png).
- **On Alder:** preinstalled in M1; in M2 the shell names the grove a window runs in ([`08i-groves-in-the-shell`](../design/mockups/08i-groves-in-the-shell.png)).

**Decided by the owner on 10 December 2026: Groves 0.1 is the cards.** Design v3 also draws 0.1 in a smaller form, a plain list ([`m1-4-groves-early`](../design/mockups/m1-4-groves-early.png)); the first code already draws the cards of the full design, and 0.1 ships those. The seven points under that image still apply, read on cards. Open VS Code is in 0.1 as best effort: it works where VS Code and its Dev Containers extension are on the host, and says why where it cannot; the supported mechanism is 1.0. Alder's M1 needs both Open actions.

**Terminal (owner, 12 December 2026).** Groves has no terminal of its own ([#433](https://github.com/alderlinux/alder/issues/433)). "Open terminal" uses the shared [Open in Terminal offer](https://github.com/alderlinux/alder/issues/476) to request a tab in [Alder Terminal](rfcs/2026-12-12-alder-terminal.md), whose only backend is VTE. Alder Terminal has been in the image since 20 December ([#377](https://github.com/alderlinux/alder/issues/377)). Terminal takes the handoff since [#1350](https://github.com/alderlinux/alder/issues/1350), shown in the dev VM ([evidence](evidence/apps/terminal/README.md)); a folder inside a grove other than where entry starts is not used yet ([#1008](https://github.com/alderlinux/alder/issues/1008)).

What Groves proves early: the engineering method on something small, the design language in real GTK, and whether anyone wants it. The [Groves RFC](rfcs/2026-12-10-groves.md) records the original plan. The source and [backlog](https://github.com/alderlinux/alder/issues?q=is%3Aissue+label%3Aapp%3Agroves) moved here on 12 December 2026 ([#341](https://github.com/alderlinux/alder/issues/341), [#342](https://github.com/alderlinux/alder/issues/342)).

### Groves 0.1 working test plan

Both checks are required. Use disposable test systems and synthetic accounts, boxes and files only. While Flathub is parked, neither check requires publication there or installation from it. This [working plan](https://github.com/alderlinux/alder/issues/1034) records no pass, waives no gate and leaves the [release decision](../GOVERNANCE.md) with the owner.

**Native release test ([#533](https://github.com/alderlinux/alder/issues/533)).** Boot the [Alder release image](../image/README.md#the-release-image-and-the-development-overlay) without the development overlay. Sign in as an ordinary user and launch the preinstalled `/usr/bin/groves` with that user's rootless Podman. Record the booted image digest from `bootc status`, the Groves, Terminal and Podman versions and, for each step, what was observed and whether it passed, failed or was blocked.

1. Create an Ubuntu grove. Watch the card show real pull and setup progress, then Running.
2. Choose **Open terminal** on the card. Alder Terminal must open a tab inside the grove, with the grove's name first in the title. In that tab verify Ubuntu in `/etc/os-release`, install a compiler and run it. Without Alder Terminal this step is blocked: neither the missing-terminal toast nor a direct `groves run` counts.
3. Close Groves and reopen it. The same grove still shows the same state.
4. Stop the grove from a host terminal. Watch the card change to Stopped without refreshing. Choose **Open terminal** again: the grove starts, the card reads Running and the tab opens in it.
5. Adopt an existing box made by Distrobox. Open it from its card. Compare before and after: its definition, mounts and home are unchanged.
6. Confirm deletion of the Ubuntu grove with the default choice. The container is gone; `~/Groves/<name>` and its files stay in place, not in the Trash. Repeat with a second grove, explicitly choosing to move its home to the Trash. Find that home and its files there. A shared `~/Projects` file survives both deletions.
7. Complete and record the [design parity review](design-parity.md) against the [Groves mockups](../apps/groves/docs/parity.md), including the [seven 0.1 points read on cards](../apps/groves/docs/design.md#what-01-is).

**Portability ([#531](https://github.com/alderlinux/alder/issues/531)).** On every release candidate run a separate job on each **host**: Fedora Workstation, Fedora Silverblue, Ubuntu, Arch and Debian. Five guest images on one host do not count. On each host create, enter, update and delete a grove; check that its home and a project file survive. Record each result with the Groves and Podman versions. Note missing defaults (socket, subordinate ID ranges, cgroup controllers) and check that the diagnosis screens cover them. These jobs cannot substitute for the booted Alder test, or vice versa.

> **Historical exit test, not passed** ([#533](https://github.com/alderlinux/alder/issues/533), [#793](https://github.com/alderlinux/alder/issues/793)). The [one-host result](../apps/groves/docs/status.md#the-01-exit-test-36-run-on-10-december-2026) used a local Flatpak, not Flathub. It did not exercise adoption of a real Distrobox box or moving a home to the Trash.
>
> **Exit test (Groves 0.1).** On Fedora Workstation, Fedora Silverblue, Ubuntu, Arch and Debian: install from Flathub; create an Ubuntu grove; watch real progress; open a terminal in it and install a compiler; close the app and reopen it to the same state; stop the grove from a host terminal and see the card follow; adopt an existing Distrobox box without changing it; delete the grove and find its home in the Trash only when asked.

## Phase 0: prove it (6 to 8 weeks)

The goal is to answer, as cheaply as possible, the questions that could invalidate the plan. Nothing built here needs to be finished. It needs to be real: on a reference laptop, not in a nested window.

### The five gates

| Gate | Question | Passes when |
| --- | --- | --- |
| **1. The session** | Does a KWin session run without Plasma's shell? | On one reference laptop: sign in to a session with KWin, PowerDevil, KScreen, the portals and the authentication agent, and no `plasmashell`. Lid, sleep and wake, brightness keys, a second monitor, a screen share from a browser and an authentication prompt all work. What needed a workaround is written down. |
| **2. The taskbar** | Can a GTK surface be the taskbar on KWin? | A GTK 4 layer-shell surface lists KWin's real windows, shows the focused one, activates on click and reserves its edge. `kill -9` it: windows stay, audio plays, it is back within two seconds showing the right state. |
| **3. Lock and login** | Can the lock and login screens be Alder's? | Both are themed from the tokens, at the same scale and with the same type, and the screen never flashes another look between firmware logo and desktop. |
| **4. An effect** | Can Alder own window motion? | One KWin effect written by Alder (window open and close) runs with the motion tokens' curve and duration and misses no frame on the reference laptop. |
| **5. Text** | Is text as good as the best platform's on this panel? | The text lab exists; the first photographs of GTK, Chromium and Qt text on the reference panel, at its default scale, are in the repository beside the same text on the reference platform, and the differences are listed. |

### What Phase 0 looks like

Rough, on purpose. Three images, none of them Alder's design: [`p0-1-plasma`](../design/mockups/p0-1-plasma.png) is stock KDE Plasma booted from the Alder image, updating itself and rolling back; [`p0-2-first-bar`](../design/mockups/p0-2-first-bar.png) is KWin without Plasma's shell, a black screen and a plain GTK bar listing real windows; [`p0-3-theme`](../design/mockups/p0-3-theme.png) is GNOME apps and that bar in Alder's colours through a generated `gtk.css`. Nineteen points under them. The lock and login screens, the first effect and the text lab are not drawn; those gates close on photographs.

### And the image

The questions the first plan asked of the base still stand, and they are cheap. A development recipe has already been built, installed to a disk image with `bootc install to-disk --via-loopback` and booted in a virtual machine as far as Plasma's first-boot screen ([image notes](../image/README.md)); the steps below are that, done by CI, signed, and finished:

| Step | Done when |
| --- | --- |
| **The image boots.** Build [`image/Containerfile`](../image/Containerfile) in CI, push it, sign it, turn it into a disk image, boot it. | A VM reaches the login screen (Plasma Login Manager on Fedora 45), a user signs in to stock Plasma, `bootc status` shows the Alder image by digest. |
| **A → B → A.** Publish a second image with a visible version marker. | In one VM: A finds B, stages it, reboots into B; a file created under A is intact; the retained A boots and still sees the file. An interrupted download leaves A usable. |
| **The workspace is strict from day one.** Tiers, layers, `cargo tauten check`, `cargo deny check`, the first proved claim. | CI is green with a shrinking baseline; `alder-kernel` exists and one claim about the window model is recorded `proved`. |

### From private installation to a public download

**Done for the pre-alpha ISO, 21 December 2026.** The four checkpoints below were passed in VMs for the first public ISO ([receipt](evidence/first-boot/rc1-gate.md), [#1120](https://github.com/alderlinux/alder/issues/1120)); their milestones are closed or close with their last open issue. Secure Boot and real hardware were not part of it. The text is kept as the record of what the checkpoints were; each later ISO has one milestone and one gate ([#1354](https://github.com/alderlinux/alder/issues/1354) for the second, [#1502](https://github.com/alderlinux/alder/issues/1502) for the third).

The [18 December test](evidence/first-boot/deployment.md) reached two ordinary Alder sign-ins on an encrypted target with the installer removed. The same ISO failed at lower guest memory. It also exposed a failed remount, missing compression, a default Plasma selection and missing applications. This is **Phase 0 evidence**, not a release or a new channel.

| Checkpoint | Exit test |
| --- | --- |
| [ISO 1 · install](https://github.com/alderlinux/alder/milestone/17) | Verify the source and targets, cancel safely, then install offline from scratch. Verify the unselected disk's bytes and its independent boot. Unlock, sign in and inspect the actual mounts on two target-only cold boots. |
| [ISO 2 · use](https://github.com/alderlinux/alder/milestone/18) | Save and reopen work through real handlers, use Terminal and Groves, exercise Settings and media. Reproduce reported bugs on blank disks after each fix. Separately test Secure Boot, signed updates, refusal of untrusted updates and rollback with home intact. |
| [ISO 3 · qualify](https://github.com/alderlinux/alder/milestone/19) | Clear redistribution and installed access defaults, promote only the tested OS digest, build and sign the final installer, then requalify those exact bytes on the VM and reference hardware. |
| [ISO 4 · publish](https://github.com/alderlinux/alder/milestone/21) | After the owner's release decision, a visitor follows the public site, retrieves the complete installer and independently verifies its checksum and signature. [Record the result](https://github.com/alderlinux/alder/issues/1120). |

Prepare the registry, hosting, reference hardware and policy decisions in parallel. A green build, a deployed website or an unsigned development drill cannot substitute for these checks. Phase 0, M1 and M2 retain their own exit tests.

### Gate review

- **All pass:** the plan stands, and the remaining risk is execution.
- **Gate 1 or 2 fails:** fall back to ordinary Plasma in Alder's look (its panel arranged as a taskbar, Alder's theme, effects and decorations, Alder's apps) and reconsider what Alder's own shell is worth. This is a real product, and the fallback is why KWin is a safer bet than it looks.
- **Gate 3 or 4 fails:** find out whether the limit is skill or the platform, with KDE's developers, before spending more.
- **Gate 5 shows a gap:** it becomes M1 work with a named cause, or a stated limit.
- **The update loop needed anything clever:** simplify until it does not.

Also in Phase 0: name the reference machines (an owner decision that blocks gates 1 and 5), build the latency rig, and write the table that says which transition uses which motion token. The v3 mockups were imported before the backlog was created.

## M1: alpha, the author lives in it

Months 2 to 6; one or two engineers.

What it looks like: [`m1-1-desk`](../design/mockups/m1-1-desk.png), [`m1-2-launcher`](../design/mockups/m1-2-launcher.png), [`m1-3-quick-settings`](../design/mockups/m1-3-quick-settings.png), [`m1-4-groves-early`](../design/mockups/m1-4-groves-early.png), with 29 points. The v3 taskbar and three of the surfaces that open from it, each in a first, smaller form. Light only.

- **Shell:** the docked taskbar (one icon for each app, marks, the pager, the tray chevron, the status group, the clock); previews on hover with the app's icon as the picture; the launcher as a search field over apps, settings, files and windows; the notification service and toasts; a quick settings panel with Wi-Fi, Bluetooth, the power mode and volume; the wallpaper, which the shell draws; frost, with its opaque fallback.
- **KWin:** effects for window open, close, minimise and maximise and for the workspace switch; the gesture following the fingers; Alder's defaults. KDE and X11 windows keep Breeze's frame in Alder's colours.
- **Lock and login:** drawn first (v3 does not draw them), then built.
- **Not yet, by design:** live pictures in previews, the notification centre and calendar, Alder's overview, the pinned grid and the full-screen app grid, Alder's own Settings, dark, Alder's window decoration.
- **Design system:** `alder-ui` and the stylesheet, the icon set, the appearance service and the bridges for libadwaita, GTK 3, the KDE-drawn surfaces and VS Code, all generated from the tokens.
- **Apps:** Alder's own Files, Terminal, Editor and Groves (in the image since December 2026, each through its replacement test); Bazaar as the store; GNOME's everyday apps; the browser and VS Code installed at first run. Settings is KDE System Settings, in Alder's colours.
- **Groves on Alder:** preinstalled, Podman's socket enabled, a grove opens in a tab in Alder Terminal once it ships. One window per grove is the [design default](../design/v3.md#decisions).
- **Image:** CI on every merge, signed digests, a `:stable` tag, an installer image, background staging of updates.
- **Polish:** integer scale and greyscale text by default; Chromium tuned to match; a colour profile, touchpad tuning and speaker tuning for the first laptop; the seams from firmware to desktop; the defaults document; the hardware checklist.
- **Machines:** the owner's machine (owner direction, 20 December 2026: no hardware matrix). "The first reference laptop" in this section and in the exit test is read as that machine.

**Exit test (M1).** On the first reference laptop: sign in; open Files and a Flatpak GTK app; put a second window of one app on another workspace and pick it from the taskbar; restart the shell with audio playing; close the lid and open it; change the display scale and let the timed revert fire; lock and unlock with a second monitor attached; open a file chooser from a sandboxed app; share one window from a browser; create an Ubuntu grove, open a terminal and VS Code in it, and build a project there. The key-to-character and launcher budgets are measured and met. Then the softer test that matters more: the author uses Alder as their only desktop for two weeks and keeps a list of every time they wanted to leave.

## M2: public beta, the MVP

Months 6 to 10; two or three engineers, part-time design.

What it looks like: the whole of design v3. [`02-desk`](../design/mockups/02-desk.png), [`03-taskbar`](../design/mockups/03-taskbar.png), [`04-launcher`](../design/mockups/04-launcher.png), [`04b-launcher-fullscreen`](../design/mockups/04b-launcher-fullscreen.png), [`05-quick-settings`](../design/mockups/05-quick-settings.png), [`06-notifications`](../design/mockups/06-notifications.png), [`07-overview`](../design/mockups/07-overview.png), [`10-desk-dark`](../design/mockups/10-desk-dark.png), [`13-settings-appearance`](../design/mockups/13-settings-appearance.png), [`m2-1-system-updates`](../design/mockups/m2-1-system-updates.png), [`m2-2-welcome`](../design/mockups/m2-2-welcome.png), [`m2-3-maximised`](../design/mockups/m2-3-maximised.png).

- **Shell:** live pictures in previews; the grid button and the full-screen app grid; the launcher's pinned apps; the notification centre and calendar behind the clock; do not disturb; the full quick settings panel with the media card; on-screen displays; multi-monitor behaviour.
- **KWin:** the overview, as an effect in QML; Alder's window decoration, forked from Breeze's, so a KDE or X11 window matches a libadwaita one.
- **Dark:** one switch, one dark theme (warm charcoal), seven accents.
- **Groves on Alder, complete:** the grove chip on previews, in the overview, on launcher results and on toasts; groves in the launcher; progress and a menu on the Groves icon; a default grove for new terminal tabs; the first grove from Welcome.
- **Updates as a product:** the update notification, Settings → System Updates with one-click rollback, release notes.
- **Settings and Welcome:** Alder's own Settings replaces KDE's on the desk, with Appearance first, and covers what a laptop user changes in the first month; Welcome installs the browser and editor.
- **Look:** the "looks right" matrix of popular GTK and Electron apps; Bazaar's curated front page.
- **Polish:** every budget measured and met on two reference machines; every error and waiting state designed and built; system sounds; the second machine tuned; HDR checked.
- **Quality:** crash reporting, a written test matrix, comparison of every shell surface against the mockups in CI, a published list of what is not supported.

**Exit test (M2).** A stranger downloads the installer, installs Alder on a reference machine without reading documentation, creates a grove and builds something in it, and is still using Alder a week later. Fifty to two hundred outside users; a public issue tracker; every budget in the polish programme met on two machines.

## 1.0: polish

Months 10 to 24; four or five people. More than half the calendar, deliberately. This is where the product is made.

- **Feel:** every touchpad gesture, motion across the shell and KWin, session restore, docking and second-monitor behaviour, every keyboard path.
What it looks like: [`m3-1-installer`](../design/mockups/m3-1-installer.png), [`m3-2-first-run`](../design/mockups/m3-2-first-run.png), [`m3-3-accessibility`](../design/mockups/m3-3-accessibility.png), with 19 points.

- **Reach:** screen-reader labels and focus order in every shell surface, input methods, right-to-left layout, translations, high contrast, text size, reduced motion.
- **Install and first run:** [local Anaconda](installer-anaconda.md), disk encryption and first-run setup. Revisit a custom front end only for a demonstrated gap ([#212](https://github.com/alderlinux/alder/issues/212)).
- **Apps:** Settings complete, with no page falling back to KDE's; a curated Flatpak set; third-party Qt apps given the palette, fonts and icons.
- **Platform:** sealed boot if Fedora has shipped it; the third reference machine; an NVIDIA variant; hibernate, or its stated absence.
- **Project:** documentation, a release cadence tied to Fedora's, a security contact, a contributor guide.

**Exit test (1.0).** No known data-loss or lock-out bug. Every shell surface is reachable by keyboard and readable by a screen reader. Two consecutive Fedora rebases shipped on schedule. The full hardware checklist passes on three machines. The first-run-to-working-desktop path has been watched, unassisted, with at least ten people.

## After 1.0

Three or four people: rebase on Fedora twice a year, track KWin and GTK, answer users. New surfaces only when an existing one is finished.

## The first two weeks, concretely

1. Start Groves: the Podman client against a real socket, and the lifecycle machine with its claims.
2. Choose the reference machines and order what is missing.
3. On the first reference laptop, by hand: a Fedora KDE install, a second session entry that starts KWin and the services without `plasmashell`. Write down everything that breaks.
4. CI builds the image, pushes it and signs it. Boot it in a VM. Write the A → B → A script.
5. Create `alder-kernel` and move the window model's decisions into it.
6. Every open question in these documents is an issue with an owner.
