# Architecture

The rule that shapes everything below: **Alder owns what the user sees, touches and feels, and nothing underneath that it does not have to.** Every layer names what is reused, what Alder writes, and what was considered and rejected. The decisions are recorded as [RFCs](rfcs/README.md); this page is the map.

![What Alder builds and what it reuses](../design/diagrams/01-build-vs-reuse.svg)

Nothing on this page has been run on real hardware or in a real Wayland session yet. The [roadmap](roadmap.md) says what proves each part, and [scope and risks](scope-and-risks.md) says what has been checked so far.

This architecture replaced an earlier one on 10 December 2026, after an independent review: the compositor changed from cosmic-comp to KWin and the toolkit from libcosmic to GTK 4. The reasons are in the [rejected COSMIC RFC](rfcs/2026-12-10-cosmic-platform.md).

## Summary

| Layer | Choice | Alder's own work | RFC |
| --- | --- | --- | --- |
| Base OS | Fedora `bootc` image, tracked release by release | A `Containerfile`, a package list, defaults, branding | [Base image and updates](rfcs/2026-12-10-base-image-and-updates.md) |
| Boot and updates | `bootc` A/B deployments from an OCI registry, signed with cosign. Fedora's signed boot chain now; sealed boot when Fedora ships it | `alder-update`: a small service, a state machine with proved claims, and its interface | [Base image and updates](rfcs/2026-12-10-base-image-and-updates.md), [Releases and signing](rfcs/2026-12-10-releases-and-signing.md) |
| Kernel and drivers | Fedora's kernel and Mesa, unmodified; every firmware package; NVIDIA and Broadcom drivers in the one image ([Out of the box](#out-of-the-box)) | Per-machine tuning on reference hardware | [Polish programme](rfcs/2026-12-10-polish-programme.md) |
| Compositor | **KWin**, unmodified, extended through its own extension points. No second compositor | Effects, scripts, the overview and a window decoration; `alder-kwin`, one thin adapter crate | [KWin as the platform](rfcs/2026-12-10-kwin-platform.md) |
| Session services | Plasma's, without `plasmashell`: PowerDevil, KScreen, the KDE portal backend, the polkit agent, the locker and the login manager; PipeWire, NetworkManager | QML themes for the lock and login screens; a notification service | [KWin as the platform](rfcs/2026-12-10-kwin-platform.md), [Notification model](rfcs/2026-12-10-notification-model.md) |
| Shell | **Alder's**, GTK 4 on gtk4-layer-shell, in Rust (gtk4-rs, Relm4) | Taskbar, launcher, notifications, quick settings, the wallpaper | [GTK shell](rfcs/2026-12-10-gtk-shell.md) |
| Alder's apps | GTK 4 and libadwaita, in Rust | Groves, Files, Terminal, Editor, Monitor, Settings, Welcome, the update interface, the installer's front end | [GTK shell](rfcs/2026-12-10-gtk-shell.md) |
| Look across toolkits | One generator, one writer; colours, fonts, icons and cursors only for other people's apps | `alder-theme-bridges` and the appearance service | [Theming tiers](rfcs/2026-12-10-theming-tiers.md) |
| Settings | Plain text: one TOML file per area under `~/.config/alder/`, layered over the image's defaults; no dconf or GSettings of Alder's own; KDE's, KWin's and GTK's files are derived | `alder-config`, its adapter, the generators, the reference page | [Configuration in dotfiles](rfcs/2026-12-12-config-in-dotfiles.md) |
| Apps | Flatpak from Flathub; Bazaar is the store; Alder Terminal is the terminal, and there is none until it ships; GNOME's everyday apps; Chrome and VS Code installed on the user's machine, never baked in | Curation and defaults | [Default apps](rfcs/2026-12-10-default-apps.md), [Default browser](rfcs/2026-12-10-default-browser.md), [VS Code](rfcs/2026-12-10-vscode.md) |
| Development | Groves: Ubuntu, Fedora, Arch or Debian environments on rootless Podman | **Groves**, an app in [`apps/groves`](https://github.com/alderlinux/alder/tree/main/apps/groves), shipped in the Alder image (Flathub is parked) | [Groves](rfcs/2026-12-10-groves.md), [Groves engine](rfcs/2026-12-10-groves-engine.md) |
| Finish | Named reference machines, budgets and golden samples | The polish programme | [Polish programme](rfcs/2026-12-10-polish-programme.md) |
| Engineering | Tauten for the toolkit-free core crates; toolkits at the edge | The crate map in [engineering.md](engineering.md) | [Engineering discipline](rfcs/2026-12-10-engineering-discipline.md) |

## Base OS: derive, do not build

**Choice: `FROM quay.io/fedora/fedora-bootc`**, plus the desktop packages, plus Alder's binaries. The recipe is in [`image/`](../image/README.md).

What this buys: a kernel that tracks upstream closely, Mesa and firmware updates, SELinux policy, a security team, and a boot chain already signed by a key that firmware trusts. KWin, Plasma's services, GTK and GNOME's apps are all packaged in Fedora, which ships Atomic variants of both desktops, so the entire platform layer installs from the distribution's own repositories ([landscape](landscape.md#fedora-atomic-and-bootc)).

What it costs: Fedora releases every six months and supports each release for about thirteen. Alder must rebase twice a year. Fedora's trademark rules mean a derived image has to remove Fedora branding. Both costs are small next to maintaining a distribution.

| Alternative | Verdict |
| --- | --- |
| **BuildStream + Freedesktop SDK** (GNOME OS and Bluefin Dakota do this) | Rejected for a tiny team. Alder would maintain build recipes and security updates for every component not in the SDK: NetworkManager, BlueZ, CUPS, PipeWire, the whole desktop. Reproducibility is the real benefit; pinning the base image digest and the package set gets most of it. |
| **A kernel imported from another distribution** | Rejected. It splits the hardware stack across two vendors. NVIDIA modules, Secure Boot signatures and firmware expectations follow the kernel's distribution, and Alder would own every mismatch. |
| **Arch packages + mkosi + systemd-sysupdate** (KDE Linux, ParticleOS) | A good second choice, and closer to the systemd project's own direction. Rejected for now because a rolling base moves the qualification burden onto Alder, and because the tooling for derived images and registries is less finished than bootc's. |
| **NixOS** | Powerful and proven for small teams, with atomic generations and rollback. Rejected because the result is a NixOS configuration more than an appliance image, the learning curve becomes a hiring filter, and it differs from where image-based desktops are converging. Reasonable people would choose it. |
| **Debian or Ubuntu base** | bootc support is unofficial; Ubuntu's own image-based story is Ubuntu Core and snaps. |
| **From scratch** | No. |

### Out of the box

Owner direction, 12 December 2026: nothing to install or configure on first boot. The release image has no package manager, so everything a person would otherwise add is baked in, and the image's size, patent-encumbered codecs and non-free firmware and drivers are not reasons to leave anything out. It is one image for every machine. [`image/check-media.sh`](../image/check-media.sh) proves each line below is present; the list of what a container cannot show is in [`image/README.md`](../image/README.md#out-of-the-box).

| Area | In the image |
| --- | --- |
| Video and audio | RPM Fusion's full ffmpeg (H.264, H.265, AAC, AV1, MP3, and the rest), GStreamer good, bad, ugly, libav and OpenH264; hardware decode and encode through VA-API for AMD, Intel and NVIDIA |
| Flatpak apps | The runtime's codecs extension is preinstalled with the apps, so Flathub apps play the same formats |
| Images | HEIC, AVIF, JPEG XL and WebP through glycin, Qt and the thumbnailers |
| Disks and archives | NTFS, exFAT, FAT, UDF, HFS+, SMB, NFS and SSHFS; 7z, RAR, zip, tar and the rest |
| Phones | Android over MTP and iPhone over `usbmuxd` and AFC |
| Printing and scanning | CUPS with driverless IPP, network and USB printers found by themselves; Gutenprint, HPLIP and Foomatic for the rest; SANE with `sane-airscan` |
| Bluetooth | BlueZ, file transfer, PipeWire with SBC, AAC, aptX, LDAC and LC3, and headset calls (HFP and HSP) |
| Sharing | A Samba server that listens only while a folder is shared from Files, and wsdd so Windows lists the machine; `.local` names through Avahi; firewalld, with every new network untrusted |
| Fonts | Noto including CJK and colour emoji; Liberation, Carlito and Caladea in place of Arial, Times New Roman, Courier New, Calibri and Cambria |
| Machine | Every `linux-firmware` package, firmware updates through fwupd, power profiles, thermald, zram swap, VPN and mobile-broadband plugins |

Apps for the parts that have no interface yet (Bluetooth, sharing, printers) are issues in the Settings and Files milestones; until they ship, the services work with the host's own tools.

### Boot and updates

![From a commit to an updated machine](../design/diagrams/03-image-and-updates.svg)

- **Now:** bootc's ostree backend with GRUB and bootupd, which is what Fedora Atomic ships and supports. Secure Boot works through Fedora's shim and signed kernel with no key enrolment by the user. Disk encryption is LUKS2 set up by the installer.
- **Later:** signed unified kernel image, systemd-boot and bootc's composefs backend, which seals the root filesystem digest into the boot chain. Adopt it when Fedora ships it by default ([landscape](landscape.md#fedora-atomic-and-bootc)). Nothing in Alder's own code depends on which backend is underneath.
- **Updates as an experience:** `alder-update` asks bootc to fetch and stage the new image in the background, verifies its signature, and raises one notification. The user restarts when they choose. The previous deployment stays on disk and is one click away in Settings. Flatpak apps update separately on their own schedule. The update notification says what happened, what will happen and how to undo it.
- **The update decisions are a state machine with claims**: an image is never staged before its signature is verified, the last deployment that booted is never removed, and a rollback is not undone by re-offering the same image ([verification](verification.md)).
- **Release flow:** build a candidate, sign the digest, qualify that digest in a VM, promote the same digest to `:stable`. Promotions are serialised so a slower job cannot supersede a newer release ([Releases and signing](rfcs/2026-12-10-releases-and-signing.md)).

## Compositor: KWin, extended

**Choice: KWin, unmodified, with Alder's own effects, scripts and window decoration. Alder commits to it; there is no second compositor.**

Sorting what a user feels by the component that produces it shows why the compositor matters more than the shell:

| What the user feels | Produced by |
| --- | --- |
| Window open, close, minimise, maximise, snap | Compositor |
| Workspace switch and its touchpad gesture | Compositor |
| Overview, window switcher | Compositor |
| Shadows and rounded corners on windows | Compositor and the app's own decoration |
| Latency from input to photon, frame pacing, variable refresh | Compositor and kernel |
| Colour management, HDR, night light, fractional scaling | Compositor |
| Screen locking | Compositor and its locker |
| Taskbar, launcher, notifications, quick settings | Shell |
| Text, scrolling, in-app animation | Each app's toolkit |

A shell on a compositor it cannot change controls one row. KWin is complete, and it is the one complete compositor that is open to an outside shell (layer-shell) and to outside effects, scripts and decorations without a fork.

| Alternative | Verdict |
| --- | --- |
| **cosmic-comp** | The earlier plan, chosen because it is Rust. No HDR, colour management, night light or session restore yet; not extensible without a fork. |
| **Mutter** | Complete, with the most refined motion; no layer-shell, so an outside shell means forking gnome-shell. |
| **niri, Hyprland** | Lacking colour management, or on a 0.x base with breaking releases; each carried by one principal author. |
| **Own compositor on Smithay** | Years, and the whole budget. |

**The risk** is that KWin without Plasma's shell is a configuration KDE does not test and few have tried. Phase 0 exists to find out. The fallback is ordinary Plasma in Alder's look.

## The running session

![The running session](../design/diagrams/02-session-architecture.svg)

- **KWin** owns the screen, input and windows. Inside it run Alder's effects and scripts and, from M2, Alder's overview and window decoration. KWin draws no wallpaper without Plasma's shell, so Alder's shell draws it, as a layer surface on the background layer.
- **Plasma's services** run without Plasma's shell: power management, display configuration, the portal backend for screen sharing and shortcuts, the authentication agent, the locker.
- **Alder's shell** is four small GTK processes, each a systemd user unit that restarts on its own: `alder-taskbar`, `alder-launcher`, `alder-notifications` (with the service `alder-notifyd`) and `alder-quick-settings`. They are layer-shell surfaces. They learn about windows from `alder-kwin` and about the machine from `alder-system`.
- **What the shell needs from KWin**, as [design v3](../design/v3.md#what-each-element-depends-on) read it in source: the window list through KDE's window-management protocol, which KWin grants only to a client whose desktop file names it; blur behind the taskbar and panels through `ext-background-effect-v1`, which sets the floor at KWin 6.7 and GTK 4.24; a window's picture for the hover previews through KWin's screencast protocol. The taskbar hosts the tray's StatusNotifierWatcher itself, and Alder answers the Settings portal itself, because in Plasma both jobs belong to the shell or follow its palette. None of this has been run; Phase 0 and M1 settle it.
- **The restart rule:** kill any Alder shell process and every window stays open, audio keeps playing, and the process is back within a second showing the correct state. The state a surface shows is rebuilt from a snapshot, and that it equals what the surface showed before is a [proved claim](verification.md).
- **Groves** is an ordinary app. The shell knows about groves through a small D-Bus interface Groves owns; the shell never talks to Podman.

## Toolkit and shell

**Choice: GTK 4 for the shell and for Alder's apps, in Rust through gtk4-rs and Relm4; libadwaita for the apps.**

One toolkit, one stylesheet, one text renderer. The shell's buttons are the apps' buttons, and Alder's apps are siblings of Bazaar and GNOME's apps on the same desk. Input methods and screen-reader support are mature. Styling is CSS generated from the tokens.

The cost: GTK was not designed as a shell toolkit. gtk4-layer-shell hooks into GTK's Wayland calls and rests on one maintainer. And Rust written against a C object system is less pleasant than a native Rust toolkit, which is one more reason every decision lives in toolkit-free crates and the GTK code only presents.

| Alternative | Verdict |
| --- | --- |
| **libcosmic (iced)** | The earlier plan. A second toolkit beside the GTK apps on the desk; experimental accessibility. |
| **GPUI** | Feasible as a layer-shell toolkit (it was run on KWin). Text renders differently from GTK's; open problems with dead keys and fractional scales. A challenger for the taskbar only, re-tested against written criteria. |
| **Qt Quick** | Native to KWin; a second language for the whole shell. Used only for the pieces that live inside KWin and Plasma: effects, the lock screen, the login screen. |

Inside its windows Alder looks like a libadwaita desktop, on purpose. The identity comes from the shell, the type, the colour and the motion.

## Apps

- **Alder writes** its core apps, in one workspace ([#292](https://github.com/alderlinux/alder/issues/292)): Groves, Files, Terminal (on VTE, GTK 4's terminal widget; it will be the one terminal on the desk), Editor (not an IDE), Monitor and Settings, plus Welcome, the update interface and, later, the installer's front end. It writes no browser and no store.
- **The apps work together, and nothing is built twice.** Each job has one owner: Terminal runs shells (Groves opens a grove in it, and has no terminal of its own), Files browses, Editor edits, Monitor shows processes and groves, Settings holds every setting. An app that needs another's job calls that app through its command or D-Bus interface; logic two apps need lives in one shared crate ([design principle 8](../design/v3.md#principles)).
- Alder ships **no Ghostty** (owner decision, 12 December 2026): **Alder Terminal** (GTK 4 and VTE, [#297](https://github.com/alderlinux/alder/issues/297)) is the only terminal, and the image has none until it ships. Alder owns **Groves, Files, Terminal, Editor, Monitor and Settings** ([monorepo and app architecture RFC](rfcs/2026-12-11-monorepo-and-app-architecture.md), accepted 12 December 2026), and the image carries **no stand-in** for any of them: no GNOME Files, Text Editor, system monitor or terminal is installed, and `image/check-apps.sh` fails an image that has one. Each arrives when it passes its RFC's replacement test. Calendar, Calculator, the image viewer, the video and music players stay GNOME's ([#281](https://github.com/alderlinux/alder/issues/281)). **Bazaar** is the app store, with a front page Alder curates.
- **Chrome and VS Code** are defaults that cannot be redistributed. They are installed on the user's machine at first run and never baked into the image ([browser](rfcs/2026-12-10-default-browser.md), [VS Code](rfcs/2026-12-10-vscode.md)).
- **Settings is Alder's own, from M2.** In M1 the Settings on the desk is KDE System Settings in Alder's colours. After that, KDE's modules stay installed as the fallback for hardware pages Alder has not written yet, off the default desk.
- Everything graphical that is not part of the system is a Flatpak. There is no package manager and no Homebrew on the host.

## Development: Groves

A grove is its own Linux in a rootless Podman container, with its own packages and, by default, its own home under `~/Groves/<name>`. Groves shows each as a card: open a terminal, open VS Code attached, update, reset keeping the home and projects, export apps, delete.

Groves is a real application, not a wrapper: it talks to Podman's API over its socket, sees events as they happen, and never runs the `distrobox` command. Inside a grove it reuses Distrobox's first-start scripts at first, so any image works and existing Distrobox boxes can be adopted; later its own init program starts curated images in seconds.

**Groves ships first**, in the Alder image; Flathub is parked (owner, 11 December 2026). It proves the engineering method and the design language on something small. It lives in [`apps/groves`](https://github.com/alderlinux/alder/tree/main/apps/groves).

Bazaar is for apps; Groves is for development environments.

## One look across toolkits

| Tier | Apps | What Alder controls |
| --- | --- | --- |
| **Native** | Alder's shell and apps | Everything |
| **Siblings** | libadwaita, GTK 4 and GTK 3 apps: GNOME's apps, Bazaar | Light/dark, accent, surface colours, fonts, icons, cursor |
| **Alder's KDE-drawn surfaces** | Window decorations, lock and login screens, authentication and portal dialogs | Colours, type and metrics |
| **Tolerated** | Electron and Chromium apps | Light/dark, native Wayland, text tuned to match GTK; a theme for VS Code |
| **Tolerated, later** | Third-party Qt apps | Palette, fonts, icons. Low priority, outside the MVP |
| **Legacy** | X11 apps | Scaling only |

Every theme file is generated from `design/tokens.json` by `alder-theme-bridges`, and one appearance service applies a change of style or accent everywhere at once. For other people's apps Alder sets colours, fonts, icons and cursors and never restyles a widget's structure ([Theming tiers](rfcs/2026-12-10-theming-tiers.md)).

## Finish is designed in

Polish is most of the product and was absent from the first plan. It is now a programme with its own RFC: two or three named reference machines; a text lab with photographed golden samples; integer scale and a measured colour profile by default; latency and frame budgets measured with a rig; a motion specification shared by the shell and the KWin effects; speaker and touchpad tuning per machine; one look from the firmware logo to the desktop; designed error states. A milestone that misses a budget on reference hardware does not close ([Polish programme](rfcs/2026-12-10-polish-programme.md)).

## Engineering discipline

Alder follows the [Tauten](https://github.com/tauten-dev/tauten) profile for the code it owns end to end. Decisions (what the taskbar shows, whether an update may be staged, what happens to a grove, which notifications are visible) are pure functions in `no_std` kernel crates and sans-IO machines in `core` crates, with nominal types for identifiers and units and with claims that are proved, modelled or property-tested. GTK and Relm4 presentation, the KWin adapter and the D-Bus adapters are `edge`. The QML inside KWin and the session is outside the profile and is kept free of logic. The crate map is in [engineering.md](engineering.md) and the claims in [verification.md](verification.md).

## Languages

Rust is a strong preference, not a requirement.

| Part | Language |
| --- | --- |
| Everything Alder writes from scratch: the shell, the apps, Groves, the update service, the generators | Rust |
| The toolkit under them | GTK 4 and libadwaita (C), through gtk4-rs |
| Pieces that live inside KWin and Plasma: effects, scripts, the overview, the lock and login screens | QML and JavaScript, small and without logic |
| The window decoration (M2) | C++: a fork of Breeze's KDecoration3 plugin, because KWin's simpler theme format cannot round a corner. Alder's only C++ |
| Reused: kernel, systemd, Mesa, PipeWire, KWin, Plasma's services, Qt, Flatpak, Podman, Bazaar, GNOME's apps | C, C++, Go, and staying that way |
| Design tooling under `tools/` | JavaScript; not part of the product |

## Licences

Alder's code is GPL-3.0-only. Nothing it links requires that: GTK and libadwaita are LGPL and their Rust bindings are permissive. The choice is practical: Groves bundles Distrobox's GPL-3.0-only scripts, and Alder's KWin and session pieces derive from KDE's GPL code. The design tokens are MIT so the design language can be reused elsewhere. "Fedora", "KDE" and "GNOME" are trademarks, so none appears in Alder's branding. The reasoning is in the [repository and licensing RFC](rfcs/2026-12-10-repository-and-licensing.md).
