# Landscape, December 2026

What the relevant projects look like today, and what each means for Alder. This is a dated snapshot (9 and 10 December 2026) and is not kept current line by line; an RFC that depends on a fact here re-checks it. Statements are marked by how they were established:

- **[checked]** read from a primary or news source on 9 December 2026; links at the end of each section.
- **[probed]** observed directly by querying the Fedora 45 `bootc` base image and its repositories.
- **[review]** established by the independent review of 10 December 2026, from project sources and release notes, or by its two spikes.
- **[background]** general knowledge of the project that was not re-verified here. Treat as likely but confirm before depending on it.

## KWin and Plasma

- Plasma 6.8 was released on 14 October 2026; the latest KWin tag is 6.8.4 (1 December). Plasma 6.6 is a long-term-support release. 6.8 is Wayland-only; X11 apps run through Xwayland. **[review]**
- KWin has HDR with colour profiles, colour management, night light, fractional scaling, variable refresh, direct scan-out, session restore for apps that opt in, input methods, and the most complete accessibility of the Wayland compositors after GNOME's. **[review]**
- It implements wlr-layer-shell, so an outside program can be a panel. A layer-shell bar written for the review was placed at the screen edge by KWin 6.8.4, with its space reserved. **[review]**
- It does **not** implement the cross-desktop window-list and workspace protocols. Windows and virtual desktops are exposed through KDE's own protocols, which KWin withholds only from sandboxed clients, and through KWin scripts. An upstream proposal to standardise window listing is open. **[review]**
- Effects (overview, window switcher, blur, window animations) are plugins inside KWin; effects written in QML and scripts in JavaScript are supported extension points, as are decoration themes. **[review]**
- Qt Quick text at fractional scales ignores the system's hinting settings (KDE bug 501715, still open). **[review]**
- No project was found that ships KWin without Plasma's shell, beyond one community configuration. **[review]**

**For Alder:** the one complete compositor that is open to an outside shell and to outside effects without a fork. The cost is KDE-specific interfaces for the window list, a configuration nobody tests, and QML for the pieces that live inside it ([KWin platform RFC](rfcs/2026-12-10-kwin-platform.md)).

Sources: [Plasma 6.8 announcement](https://kde.org/announcements/plasma/6/6.8.0/) · [KWin source](https://invent.kde.org/plasma/kwin) · [KWin issue 311, window listing](https://invent.kde.org/plasma/kwin/-/work_items/311) · [KDE bug 501715](https://bugs.kde.org/show_bug.cgi?id=501715)

## GTK 4 as a shell and app toolkit

- gtk4-layer-shell makes a GTK 4 window a layer-shell surface. The review ran a bar and a second surface with GTK 4.24 and gtk4-layer-shell 1.3 on sway, at scales 1 and 2. It was not run on KWin. **[review]**
- gtk4-rs (MIT) and Relm4 (Apache-2.0 or MIT) are the Rust bindings and an Elm-style layer over them. **[checked]** on 10 December from their repositories.
- GPUI 0.3.0 builds from crates.io on stable Rust and can draw layer-shell surfaces; the review ran one on sway and on KWin. Its text renders differently from GTK's, and it has open problems with dead keys and fractional scales. **[review]**
- GNOME's apps, Ghostty and Bazaar are GTK 4 and libadwaita. **[checked]**

**For Alder:** one toolkit for the shell, Alder's apps and most of the default desk ([GTK shell RFC](rfcs/2026-12-10-gtk-shell.md)).

Sources: [gtk4-layer-shell](https://github.com/wmww/gtk4-layer-shell) · [gtk4-rs](https://github.com/gtk-rs/gtk4-rs) · [Relm4](https://github.com/Relm4/Relm4)

## Distrobox, Podman and the apps around them

- Distrobox 1.8 is shell scripts; a rewrite in Go (2.0, release candidates) is under way. Its container-side scripts are GPL-3.0-only. **[review]**; the licence header was read again on 10 December.
- The existing graphical front ends (BoxBuddy, DistroShelf, Kontainer) run the `distrobox` command and parse its output. Pods talks to Podman's socket and has no notion of a development environment. **[review]**
- Podman's REST API over the user's socket offers create, streamed pulls, exec with a terminal, logs, events and stats. No maintained Rust client covers the current API. **[review]**

**For Alder:** room for a real application, which is Groves ([Groves](rfcs/2026-12-10-groves.md), [Groves engine](rfcs/2026-12-10-groves-engine.md)).

Sources: [Distrobox](https://github.com/89luca89/distrobox) · [Podman API](https://docs.podman.io/en/latest/_static/api.html)

## COSMIC

- First stable release ("Epoch 1") shipped with Pop!_OS 24.04 in December 2025, described by System76 as the result of more than three years of work. The desktop was announced in 2021. **[checked]**
- Point releases arrive every week or two. Epoch 1.11 was released on 20 October 2026; Fedora 45's repositories carry **1.12.0** for every COSMIC component today. **[checked] [probed]**
- System76 published a roadmap for Epochs 2 and 3 in February 2026. Epoch 2 lists an iced rebase (reactive rendering, input-method and fcitx support, widget animations, window drop shadows), a frosted blur effect and a Vulkan renderer in the compositor, a Qt 6 platform theme ("CuteCOSMIC"), an on-screen keyboard, named workspaces and better screen-reader flow. Epoch 3 lists desktop-wide animations, HDR, night light, session restore and customisable gestures. No dates were given; each epoch was described as six to eight months of work, delivered continuously. **[checked]**
- Some of that has landed in 1.x releases: a system monitor (1.1), per-app volume (1.6), GPU-rendered launcher (1.10), `xdg-dialog` and multi-GPU fixes (1.11), and an on-screen keyboard package exists in Fedora. Which of blur, input methods and HDR have shipped by 1.12 was **not verified**. **[checked] [probed]**
- Reception: praised for pace; criticised for bugs and for visual inconsistencies such as mismatched corner radii and uneven margins. **[checked]**
- Team size is not published. From public activity it looks like roughly ten to fifteen full-time engineers; this is an estimate. **[background]**
- Licences: compositor and apps GPL-3.0, `libcosmic` MPL-2.0. **[background]**

**For Alder:** COSMIC was the platform in Alder's first plan, because it is the only complete desktop written in Rust. The independent review found that its compositor lacks HDR, colour management, night light and session restore, that it cannot be extended with effects without a fork, and that its toolkit would be a second one beside the GTK apps on the desk. Alder no longer builds on it ([rejected RFC](rfcs/2026-12-10-cosmic-platform.md)).

Sources: [COSMIC Epoch 2 and 3 roadmap](https://system76.com/blog/post/cosmic-epoch-2-and-3-roadmap) · [Epoch 1.11](https://phoronix.com/news/COSMIC-Epoch-1.11) · [Epoch 1.10](https://phoronix.com/news/COSMIC-Epoch-1.10) · [Epoch 1.1](https://phoronix.com/news/COSMIC-Epoch-1.1) · [Epoch 1.6](https://phoronix.com/news/COSMIC-Epoch-1.6) · [Pop!_OS 24.04 release letter](https://system76.com/blog/post/pop-os-letter-from-our-founder) · [COSMIC's first seven months, with reader comments](https://www.osnews.com/story/145585/cosmic-des-first-seven-months/)

## niri

- A scrollable-tiling Wayland compositor in Rust on Smithay. Release 26.04 (April 2026) added background blur through the `ext-background-effect` protocol, with a cheap "x-ray" mode and a true mode that required reworking parts of Smithay's renderer. It also added screencast IPC and moved to its own GitHub organisation. Earlier releases added an overview, floating windows, an Alt-Tab switcher and built-in X11 support. **[checked]**
- Fedora 45 packages niri 26.04. No later release was found. **[probed]**
- Developed primarily by one maintainer with contributors. It is a compositor only; people pair it with separate bars and shells. **[background]**

**For Alder:** proof that one very good engineer can build a first-class compositor in about three years, and that Smithay can carry it. It is also proof of how long that takes. Alder does not use niri: it has no colour management or HDR, and its scrolling layout is a product decision in itself ([architecture](architecture.md#compositor-kwin-extended)).

Sources: [niri 26.04 coverage](https://linuxiac.com/niri-26-04-brings-long-awaited-blur-support-to-the-wayland-compositor/) · [niri releases](https://github.com/niri-wm/niri) · [niri 25.11](https://phoronix.com/news/Niri-25.11)

## Smithay

- The Rust library both cosmic-comp and niri are built on. The latest crates.io release found was 0.7; both compositors track its git repository rather than releases. Recent work includes GPU selection, dock-disconnect fixes and the renderer changes that niri's blur needed. **[checked]**

**For Alder:** healthy, and exercised by two serious compositors. Writing a third on it is possible and is not planned ([architecture](architecture.md#compositor-kwin-extended)).

Sources: [Smithay](https://github.com/Smithay/smithay)

## Rust UI toolkits and shells

- **iced 0.14** (December 2025) added reactive rendering, input-method support, headless testing and time-travel debugging. `libcosmic` follows iced through its own fork; an iced rebase was merged into cosmic-comp in March 2026. **[checked]**
- Outside COSMIC, Rust desktop shells are hobby projects: Palladium (Slint), Vetrata (iced with `iced_layershell`), and layer-shell helper crates such as layer-shika. None is an established base. **[checked]**
- The popular shells for niri and Hyprland are written in QML (Quickshell-based) or as GTK bars, not Rust. **[background]**

**For Alder:** a native Rust toolkit that is also the toolkit of the apps on the desk does not exist outside COSMIC. Alder writes Rust against GTK instead.

Sources: [iced 0.14 release](https://github.com/iced-rs/iced/releases/tag/0.14.0) · [libcosmic](https://github.com/pop-os/libcosmic) · [cosmic-comp iced rebase](https://github.com/pop-os/cosmic-comp/pull/2154) · [iced_layershell](https://docs.rs/crate/iced_layershell/latest) · [layer-shika](https://docs.rs/crate/layer-shika/latest)

## Fedora Atomic and bootc

- `quay.io/fedora/fedora-bootc:45` exists and contains bootc 1.17.1, kernel 7.3.8 and systemd 262. Its repositories offer Flatpak, Distrobox, Podman 6, uutils-coreutils and sudo-rs. **[probed]** Probed again on 10 December: KWin, KScreenLocker, PowerDevil, KScreen, the KDE portal backend, the polkit agent and Plasma's login manager at 6.8.4 (6.8.1 at release); GTK 4.24.2, libadwaita 1.10, gtk4-layer-shell 1.3.0; GNOME Files 51.1 and Text Editor 51.0. `adw-gtk3-theme` 6.5 is packaged; Ghostty and Bazaar are not. Plasma's session is started by systemd user units, with the shell in a unit of its own (`plasma-plasmashell.service`) beside KWin's (`plasma-kwin_wayland.service`). **[probed]**
- Fedora 45 (November 2026) ships COSMIC Atomic alongside Silverblue (GNOME 51) and Kinoite (Plasma 6.8; an earlier version of this page said 6.7, which the repositories contradict). Installer ISOs are now built by Image Builder. Official bootable-container builds of the Atomic desktops are a Fedora 46 goal, and Fedora is discussing unbranded "Remix" container images for projects that derive from them. **[checked]**
- bootc's composefs backend supports install, upgrade, switch, rollback and sealed UKIs with systemd-boot, but its documentation still lists gaps (no boot counting, some commands unimplemented) and it is not the default. systemd-boot is supported only with that backend. **[checked]**
- Sealed Fedora Atomic desktop images (systemd-boot, signed UKI, composefs with fs-verity) were published in April 2026 as test images with test keys and explicitly not for production. **[checked]**
- Universal Blue's Bazzite, Bluefin and Aurora are derived Fedora Atomic images maintained by small volunteer teams and used widely. **[background]**

**For Alder:** deriving from Fedora's bootc base is the shortest path to a real, updating OS. Sealed boot is where upstream is heading, but it is not finished; adopt it when it is the default.

Sources: [What's new for Fedora Atomic Desktops in Fedora 45](https://fedoramagazine.org/whats-new-for-fedora-atomic-desktops-in-fedora-linux-45/) · [Sealed Fedora Atomic desktop images](https://planet.kde.org/siosms-blog-2026-04-27-sealed-fedora-atomic-desktop-bootable-container-images/) · [bootc composefs backend](https://bootc-dev.github.io/bootc/experimental-composefs.html) · [bootc bootloaders](https://bootc.dev/bootc/bootc-bootloaders.7.html) · [Atomic desktops as bootable containers](https://www.fedoraproject.org/wiki/Changes/BuildAtomicDesktopsWithKonflux)

## Other image-based desktops

- **KDE Linux** published its alpha in September 2025 and was about 85% of the way to beta in November 2026. It is an immutable image with atomic updates and several cached versions for rollback; a BuildStream-built edition is in testing. **[checked]**
- **Bluefin Dakota** builds a GNOME desktop from source with BuildStream on gnome-build-meta and the Freedesktop SDK, and ships it as a bootc image. It is in alpha (Alpha 5: GNOME Shell 50.3, bootc 1.16.6, systemd 260.2). **[checked]**
- **GNOME OS** uses the same BuildStream foundations with systemd-sysupdate. **[background]**

**For Alder:** these are the image-based desktops that build from source, and they are instructive. Both are run by experienced teams with an existing desktop to ship, and both have spent more than a year between "it boots" and "enthusiasts can use it". Alder derives from a maintained base instead.

Sources: [KDE Linux nearing beta](https://phoronix.com/news/KDE-Linux-October-2026) · [KDE Linux alpha announcement](https://planet.kde.org/nate-graham-2025-09-06-announcing-the-alpha-release-of-kde-linux) · [Bluefin Dakota](https://docs.projectbluefin.io/dakota/) · [Dakota Alpha 5](https://docs.projectbluefin.io/blog/dakota-alpha-5/)

## GNOME and KDE

- GNOME 51 and Plasma 6.8 are current, and Fedora 45 carries both. **[probed] [review]**
- Mutter is complete and has the most refined motion, and has no layer-shell: an outside shell means forking GNOME Shell. **[review]**

**For Alder:** GNOME supplies the toolkit and the everyday apps; KDE supplies the compositor and the session services. Rust is a strong preference for what Alder writes, not a requirement on what it reuses.

## What could not be verified

- Whether a KWin session runs well without Plasma's shell, and whether GTK's layer-shell behaves on KWin. Phase 0's gates.
- How a third party replaces KWin's lock screen; the standard session-lock protocol was not found in KWin's source.
- Which Epoch 2 items have shipped in COSMIC 1.12, and COSMIC's team size.
- Any hardware behaviour. Nothing here ran on a real display.
