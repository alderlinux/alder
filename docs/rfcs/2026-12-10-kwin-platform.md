---
rfc: "2026-12-10-kwin-platform"
title: "KWin as the platform: compositor, session services and what Alder writes inside them"
status: draft
implementation: in-progress
authors: [Claude]
created: 2026-12-10
updated: 2027-01-01
issue: https://github.com/alderlinux/alder/issues/4
milestone: null
supersedes: []
superseded_by: []
blocked_on:
  - "Phase 0 gates 1 to 3, answered on the owner's machine at the M1 gate (#1576)"
---

# RFC: KWin as the platform: compositor, session services and what Alder writes inside them

## Summary and motivation

Most of what a desktop feels like is made by the compositor: how windows open, close and snap, how workspaces slide, the overview, the latency from a key to a pixel, colour, scaling. A shell on a compositor it cannot change controls one row of that list.

Alder builds on **KWin**, the compositor of KDE Plasma. It is complete (HDR, colour management, night light, variable refresh, fractional scaling) and it is the one complete compositor that is open to an outside shell, through layer-shell, and to outside effects, scripts and decorations, without a fork. Alder runs KWin with Plasma's session services and **without `plasmashell`**: no Plasma panel, desktop or widgets. Alder's own shell takes their place ([GTK shell](2026-12-10-gtk-shell.md)).

Inside KWin, Alder writes the things that give the desktop its character: effects in Alder's motion curves, scripts for window behaviour, the overview (an effect in QML, in M2), and a window decoration that matches the title bars of GTK apps (in M2; a fork of Breeze's, in C++, because KWin's simpler theme format cannot round a corner). The lock screen, the login screen and the window switcher use KWin's and Plasma's own mechanisms, themed in QML.

There is no second compositor and no plan for one.

This is the largest dependency Alder takes, and the configuration it relies on, KWin without Plasma's shell, has little precedent. That is why it is an RFC and why Phase 0 exists.

## Observable behaviour

- A user signs in and gets Alder's taskbar, launcher, notifications and quick settings on KWin. There is no Plasma panel, no desktop widgets and no KDE branding.
- Windows open, close, maximise, minimise and snap with Alder's motion. Workspaces slide under a touchpad gesture and follow the fingers. The overview and the window switcher are KWin's, in Alder's look.
- An app that asks the compositor for a title bar gets one that matches the GTK apps beside it: the same corner radius, shadow and buttons.
- The lock screen and the login screen are in Alder's type and colours, at the right scale.
- Night light, display arrangement, power management, screen sharing, global shortcuts and authentication prompts work, provided by Plasma's services.
- **The restart rule.** Kill any Alder shell process: every window stays open, audio keeps playing, and the process returns within a second showing the correct state. KWin itself is not Alder's to restart.

## Claims and acceptance tests

Decision logic is the window model fed by KWin (claims S1 to S5 in [verification.md](../verification.md)): a model rebuilt from a snapshot equals one that saw the whole history; stale handles are inert; `apply` is total; focus is unique.

Acceptance tests are the Phase 0 gates ([roadmap](../roadmap.md#the-five-gates)):

1. A session on one reference laptop starts KWin and the Plasma services Alder needs, without `plasmashell`, and survives suspend, an external monitor and a day of use.
2. Alder's GTK taskbar lists real windows grouped by app, shows which is focused and activates one on click, fed by KWin's own window list.
3. The lock screen and the login screen are themed, and locking with a second monitor attached never shows the session.
4. One KWin effect written by Alder (window open and close) runs in Alder's curve with no missed frame on the reference laptop.

## Design and boundaries

### What is reused, unmodified

| Component | Role |
| --- | --- |
| KWin | The compositor: GPU, input, outputs, focus, stacking, tiling, virtual desktops, colour management and HDR, night light, fractional scaling, Xwayland, screen capture. |
| KWin's built-in effects and its overview and switcher | Restyled or replaced in QML by Alder, through KWin's own extension points. |
| PowerDevil, KScreen | Power management and display configuration. |
| The KDE portal backend | Screen sharing, remote desktop, global shortcuts and input capture, which need KWin. Which backend serves the file chooser and the settings portal is decided in the [theming RFC](2026-12-10-theming-tiers.md). |
| The polkit agent | Authentication prompts, in Alder's colours. |
| The screen locker and the login manager | Themed in QML. Alder does not write its own locker. |
| KDE's System Settings modules | The fallback for hardware pages Alder's own Settings has not written yet. Not on the default desk. |

Not started, not installed where avoidable: `plasmashell`, Plasma's panel and widgets, KRunner as the launcher, Plasma's notification service, KDE's applications.

### What Alder writes for KWin

| Piece | Language | Where |
| --- | --- | --- |
| Effects: window open and close, maximise, minimise to the taskbar entry, workspace slide, overview and switcher styling | QML and JavaScript | `kwin/effects/` |
| Scripts: window rules and behaviour that configuration cannot express; if chosen, the window-list bridge | JavaScript | `kwin/scripts/` |
| Decoration theme matched to libadwaita's metrics | A theme for KWin's decoration engine first; a native decoration plugin only if the theme cannot match | `kwin/decoration/` |
| Lock screen, login screen | QML | `session/` |
| Default configuration: gaps, snapping, key bindings, which effects are on | Files in the image | `image/rootfs/` |

These pieces are **outside the Tauten profile**. They are kept small and hold no logic of their own: a QML effect animates; it does not decide. Durations and curves come from `design/tokens.json` through generated constants, so the shell, the effects and the apps share one motion specification.

### The window list

KWin implements neither `ext-foreign-toplevel-list` nor `ext-workspace`. A shell learns about windows and virtual desktops in one of two KWin-specific ways:

- **KWin's own Wayland protocols**, `plasma-window-management` and `org_kde_plasma_virtual_desktop`. KWin's source restricts them only for sandboxed clients, so an ordinary shell process can bind them.
- **A KWin script** that reports windows and takes requests over D-Bus.

Neither has been exercised by Alder. Phase 0's first spike tries both and chooses. A KDE developer has an open proposal to standardise window listing; if it lands, Alder moves to it.

Whichever is chosen sits behind one crate, `alder-kwin` (edge, layer `adapter`), the only crate that names a KWin protocol or D-Bus interface. Inward it emits model events (`Opened`, `Closed`, `Focused`, `Retitled`, `MovedToDesktop`, `DesktopChanged`, `Snapshot`, `Reset`); outward it turns model actions into requests (activate, close, move, switch desktop). On reconnect the model receives `Reset` and then a `Snapshot`. The boundary is for layering and testing, not for swapping compositors.

### Identity

An app is a desktop-file ID. A window is a KWin handle valid for one connection. A title is display text. The model never matches windows by title.

### Tracking upstream

- KWin, the Plasma services and Qt come from Fedora's packages at whatever version the pinned base carries. Alder does not build or patch them.
- KWin's effect, scripting and decoration interfaces and the Plasma window protocols can change between Plasma releases. Every Fedora rebase and every Plasma feature release re-runs the Phase 0 gates as a regression suite.
- Plasma 6.6 is an upstream long-term-support release; whether Alder should track it instead of Fedora's current Plasma is an unresolved question.
- A defect found in KWin is reported upstream with a reproduction; a fix is sent as a merge request. Alder carries a patch only with an `upstream` issue that says when it is dropped.
- A standing share of engineering time is budgeted for this.

### The fallback

If KWin without `plasmashell` proves too brittle in Phase 0, the fallback is ordinary Plasma in Alder's look: Plasma's own panel laid out as the taskbar, Alder's theme and defaults, and Alder's apps on top. It is a much weaker identity. It is the honest floor of this choice, and taking it is the owner's decision at the gate review.

## What was checked

By an independent review on 10 December 2026; sources are KDE's release announcements, KWin's source tree and bug tracker.

- Plasma 6.8 (October 2026) is Wayland-only; KWin's latest tag is 6.8.4.
- KWin implements `wlr-layer-shell`. **Run:** a layer-shell bar with an exclusive zone was placed correctly by KWin 6.8.4, and KWin reduced the area for ordinary windows by its height. No pixels were seen (the test had no GPU).
- KWin's source has colour management, HDR with ICC profiles (6.7 and later), fractional scaling, session management, and the `plasma-window-management` and virtual-desktop protocols. It has no `ext-foreign-toplevel-list`, `ext-workspace` or, by its file list, `ext-session-lock`.
- QML effects are a supported extension point; the overview, the window view, blur and night light are effect plugins inside KWin.
- Known problems: Qt Quick text at fractional scales ignores the system's hinting settings (KDE bug 501715, still open); HDR regressions were reported in 6.7.

**Read in source for [design v3](../../design/v3.md#what-each-element-depends-on), on 10 December 2026, and not run:**

- The window list comes through `org_kde_plasma_window_management`. *(Corrected on 10 December 2026: this item first said KWin grants it only to a client whose desktop file lists it in `X-KDE-Wayland-Interfaces`. Run on KWin 6.8.4, it is advertised to every unsandboxed client, and withheld only from sandboxed ones, Flatpak or a Wayland security context; see [the Phase 0 findings](../kwin-findings.md#gate-2-the-window-list-route). The desktop-file key is kept as documentation. No Alder code relies on it. A Flatpak-packaged shell component would not get the interface.)* A window's picture, for the taskbar's previews, comes through `zkde_screencast_unstable_v1`, which KWin's source puts in the same sandbox-only restricted list; that is read, not run.
- From Plasma 6.7 the only blur protocol is `ext-background-effect-v1`, and GTK 4.24 binds it itself. So the floor is **KWin 6.7 and GTK 4.24**: with both, the shell needs no protocol code for its frosted surfaces; below either, the surfaces are opaque.
- KWin gives focus to any layer surface that asks for keyboard input as soon as it maps, so the taskbar, the previews and the toasts ask for none.
- KWin draws no wallpaper without Plasma's shell. Alder's shell draws it.
- KWin's simpler decoration format (Aurorae) has no corner radius. A decoration that matches libadwaita's 14 px corners is a KDecoration3 plugin in C++.

**Seen, in a development image built on 10 December 2026** ([image notes](../../image/README.md)): Fedora bootc 45 with Fedora's KDE desktop group installs, passes `bootc container lint` and boots in a virtual machine to Plasma's first-boot screen. The login manager Fedora 45's KDE ships is **Plasma Login Manager** (`plasmalogin.service`), not SDDM. That was stock Plasma with its shell, not Alder's session.

**Not verified, and it matters:**

- Probed on 10 December 2026 in Fedora 45's repositories: `kwin`, `kscreenlocker`, `powerdevil`, `kscreen`, `xdg-desktop-portal-kde`, `polkit-kde`, `plasma-login-manager` and `kdecoration` at 6.8.4, and `gtk4-layer-shell` 1.3.0. The `plasmashell` program ships inside `plasma-workspace`, and the locker, PowerDevil and the portal backend link Plasma's libraries, so the shell cannot be left off the disk by package selection alone; it is simply never started. Plasma's session is started by systemd user units, and the shell has a unit of its own (`plasma-plasmashell.service`) beside KWin's (`plasma-kwin_wayland.service`), which suggests a session can be composed without it. A dependency resolution of the image's package set succeeded (684 packages on a plain Fedora 45 container); nothing was installed.
- A working session of KWin and Plasma's services without `plasmashell` was not assembled. Which services start cleanly without the shell is unknown.
- Reading windows and virtual desktops from KWin by either route was not tried.
- The only non-Plasma shell found running on KWin is one community project that bridges through a KWin script. KDE does not test this configuration.
- Disk and memory cost of shipping KDE's frameworks beside GTK was not measured.
- Nothing was measured on real hardware.

## Compatibility and reversibility

This is the least reversible decision in the project after the base image. What limits the exposure: every decision lives in toolkit-free crates that know nothing of KWin; the shell's presentation is GTK and would survive a change of compositor; only `alder-kwin` and the QML pieces under `kwin/` and `session/` are KWin-specific, and they are small by rule.

## Alternatives

| Alternative | Verdict |
| --- | --- |
| **cosmic-comp and libcosmic** | The earlier plan. [Rejected](2026-12-10-cosmic-platform.md): the weakest on the screen today, and not extensible without a fork. |
| **Mutter** | As complete as KWin, with the most refined motion. It has no layer-shell: a shell on it is a fork of gnome-shell, rebased twice a year. That is the "heavy GNOME extension" Alder does not want to be. |
| **niri** | Distinctive and well made; no HDR or colour management; a scrolling-tiling model that is a product decision in itself. Not planned as a second backend either. |
| **Hyprland** | The features and lively motion, on a 0.x base with breaking releases and one principal author. |
| **An own compositor on Smithay** | The whole budget and then some, and Smithay has no colour management yet. |
| **Ordinary Plasma with Alder's theme** | The fallback above. Weeks of work and a weak identity. |

## Evidence and rollout

**18 December · private VM.** [Installed session](../evidence/first-boot/deployment.md): selected Alder explicitly, observed one KWin Wayland process, no `plasmashell`, an active workspace, lock/unlock, logout and a second cold login. Plasma was the initial selection ([#1111](https://github.com/alderlinux/alder/issues/1111)). This does not resolve reference-laptop services, suspend, displays or other [Gate 1](https://github.com/alderlinux/alder/issues/79) checks.

Rollout is Phase 0 ([epic, #16](https://github.com/alderlinux/alder/issues/16)): assemble the session; spike the window list; the GTK taskbar on it; theme the locker and the login screen; write the first effect. Then the [shell epic, #19](https://github.com/alderlinux/alder/issues/19) and the motion work in the [polish programme](2026-12-10-polish-programme.md).

## Unresolved questions

1. Which Plasma services does a session without `plasmashell` need, and which of them expect the shell to be there?
2. The window list: KWin's Wayland protocols, or a script over D-Bus?
3. How is Plasma Login Manager themed? (Which login manager Fedora's KDE ships is answered: on Fedora 45 it is Plasma Login Manager, not SDDM, so guidance written for SDDM themes may not apply.)
4. The decoration is a native plugin, by the reading above. How much of Breeze's must the fork carry, and what does keeping it merged with Plasma's releases cost?
5. Track Fedora's current Plasma, or hold the long-term-support release?
6. How does Alder keep KDE's own configuration tools and branding out of sight without breaking the services that expect them?

## Decision log

2026-12-10: An independent review recommended KWin with Alder's own shell in place of cosmic-comp and libcosmic.

2026-12-10: Owner approved: KWin with Alder's own effects, scripts and decoration theme; no `plasmashell`; Plasma's services (PowerDevil, KScreen, the portals, polkit) stay; lock, login and the switcher use KWin's and Plasma's mechanisms, themed in QML; no niri and no second compositor. The Phase 0 gates are the review's.

2026-12-10: Owner approved design language v3. From it, as designer's defaults the owner took as decided: KWin 6.7 and GTK 4.24 as the floor; previews drawn in the GTK shell with the overview as a KWin effect; the decoration as a C++ fork of Breeze's, in M2; the wallpaper drawn by the shell.

2026-12-10: This text drafted. Not yet accepted.

2026-12-31: Marked superseded by the [niri RFC](2026-12-31-niri-compositor-and-desk-control-plane.md).

2027-01-01: Owner: KWin stays; niri is declined. The supersession is undone and this text returns to the status it had on 30 December, a draft in progress. The choice of KWin is recorded as accepted in [The settled direction](2027-01-01-settled-direction.md), with the one condition that reopens it. Provisional, owner reviews later: the decoration fork and the effects described here leave the near-term scope, so gate 4 is parked and gates 1 to 3 are answered on the owner's machine ([#1576](https://github.com/alderlinux/alder/issues/1576)).
