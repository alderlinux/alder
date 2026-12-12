# Scope, effort and risks

Is Alder worth doing, in what form, how big is it, and what could stop it. This page is the plain version; the [architecture](architecture.md) has the reasoning layer by layer and the [landscape](landscape.md) has the sources.

## The bet

**Build a design-led desktop on borrowed foundations. Do not build a distribution from source, and do not write a compositor or a toolkit.**

The belief behind the project is that a coherent Linux desktop does not need a thousand developers, because shipping a kernel and a userland is not inherently complicated. That belief is half right, and the half that is right has become much more right in the last two years.

**Shipping the OS is no longer the hard part.** A bootable, atomically updated, rollback-capable system can now be described as a container image: a `Containerfile` on top of a maintained base, built in CI, pulled by `bootc` on the machine. The Universal Blue images (Bazzite, Bluefin, Aurora) are maintained this way by a handful of volunteers. Someone else carries the kernel, the security updates, the firmware and the Secure Boot signature.

**The desktop is where the thousand developers went.** A toolkit, a compositor, accessibility, input methods, HiDPI across monitors, colour management, screen sharing, a file manager, a settings app for every subsystem, and the patience to make them agree with each other. KDE and GNOME have each spent more than twenty-five years on it. System76 built a new one in Rust, announced in 2021 and first released as stable in December 2025, with a funded full-time team ([landscape](landscape.md#cosmic)). That is the true price of "from scratch".

So the belief holds for a tiny team only at a particular scope. A tiny team cannot build a desktop platform. It can build **the layer people see, touch and feel**, and it can make a platform somebody else built feel like one considered product. The compositors and toolkits are good. What is missing is one person's taste applied end to end, the measurement to back it, and the discipline to say no.

**Why not a theme on an existing desktop.** A layout, a theme and good defaults on Plasma get most of the way in weeks. Alder is worth building only for what that cannot give: a shell designed as one thing, motion and text tuned on named hardware, updates and development environments as products, and one look from firmware to desktop. If Phase 0 shows that KWin without Plasma's shell does not work, the themed Plasma is the fallback, and it is an honest product.

## How big is it

| Target | What it means | Effort | Elapsed |
| --- | --- | --- | --- |
| **Groves 0.1** | Groves on Flathub, on any distribution. | About 0.3 person-years, in parallel | 3 to 4 months |
| **Phase 0 proof** | The five gates on one reference laptop; the image boots and updates A → B → A in a VM. | 1 engineer | 6 to 8 weeks |
| **MVP (public beta)** | An installable image. Alder's shell, KWin effects and decorations, Settings, Welcome, updates and Groves, with the budgets met on two reference machines. | **About 2 person-years** | About 10 months with two to three engineers |
| **Polished 1.0** | Every gesture and motion, the installer, first run, accessibility and input methods, translations, a third machine, documentation. | **6 to 9 person-years** in total | About 24 months |
| **Keeping it alive** | Rebase on Fedora twice a year, track KWin and GTK, fix what users find. | 3 to 4 people | ongoing |

These are estimates. Nothing has been measured beyond the size of two small spikes and line counts of comparable programs. They assume experienced engineers and a design owner who decides quickly.

What changed with the review: the total did not fall. The MVP grew by about half a person-year (reference hardware and the polish programme, Alder's own Settings, the KWin effects and decoration, the window-list adapter) and lost the work of bending another toolkit's theme and waiting for compositor features. The money now buys things a user can feel, on a base that already has the hard ones.

For comparison, the other shapes this project could take:

| Shape | Effort to something usable | Why not |
| --- | --- | --- |
| Plasma with an Alder layout and theme | Weeks, one person | Honest and cheap, and the fallback. It cannot fix the shell's interaction design or make the system one thing. |
| **Chosen: own shell, effects and apps on KWin and GTK** | About 2 person-years to the MVP | — |
| Own shell on cosmic-comp and libcosmic (the first plan) | About 1.5 person-years to an MVP | A compositor without HDR, colour management, night light or session restore, a second toolkit beside the GTK apps, and no way to own window motion without a fork. |
| Own compositor on Smithay | Add 4 to 6 person-years | A year or more before reaching parity, with nothing to show users for it. |
| Own toolkit, compositor, shell and apps | 40 to 60 person-years | This is what COSMIC cost. |

## Biggest risks

Each is tracked as an issue labelled `risk` and reviewed when a milestone closes.

1. **KWin without Plasma's shell is an untested configuration.** KDE does not test it and few people run it. Services may assume the shell is there; behaviour may change between releases without notice. This is the largest risk, and Phase 0's first gate exists to find out. The fallback is ordinary Plasma in Alder's look.
2. **KDE-specific interfaces may change.** The window list comes from a KDE protocol or a KWin script, not from a cross-desktop standard, and effects and decorations use KWin's own APIs. The mitigation is one thin adapter (`alder-kwin`), a pinned Plasma release moved on a schedule, a standing share of time for tracking upstream, and a relationship with KDE's developers.
3. **GTK as a shell toolkit.** gtk4-layer-shell rests on one maintainer and on GTK's Wayland internals. The shell was run on another compositor in the review, not on KWin. Phase 0's second gate tests it.
4. **Two toolkits on screen after all.** The lock and login screens, the decorations and some dialogs are Qt. If they cannot be made to match GTK's text and metrics, the seam is visible in the most-seen places. Phase 0's third gate and the text lab test it.
5. **The long tail.** Accessibility, input methods, mixed-scale monitors, NVIDIA, suspend and resume. Alder now inherits KWin's and GTK's state here, which is the best available; what remains is Alder's own surfaces, and each release says plainly what it supports.
6. **Other people's apps will never match exactly.** GTK, Qt and Electron apps own their own pixels. Alder aligns colours, accent, fonts, icons, cursors and every shared dialog, and it promises exactly that and no more ([theming](architecture.md#one-look-across-toolkits)).
7. **Reference hardware narrows the audience.** Promising polish on two or three machines means saying "not tuned" about every other one. The image still runs elsewhere; the promise does not.
8. **Groves depends on a contract nobody wrote down.** At first it reuses Distrobox's container-side scripts, which are being rewritten upstream. The mitigation is a recorded contract with a differential test, scripts shipped at a pinned version, and Alder's own init for the curated images.
9. **People.** With two or three engineers, one departure is a third of the project. The mitigation is scope: everything Alder owns must be small enough for one person to hold in their head, and its decisions must be written down as types, tests and proofs instead of in someone's memory.
10. **Polish is the product, and polish is slow.** The last fifth of each surface takes as long as the rest. The roadmap gives it more than half of the calendar on purpose, the mockups say when a surface is finished, and the budgets say when it is fast enough.
11. **Apps Alder cannot ship.** Chrome and VS Code cannot be redistributed, so the defaults arrive through community Flatpak wrappers that their vendors do not support. The mitigation is a tested fallback for each ([browser](rfcs/2026-12-10-default-browser.md), [VS Code](rfcs/2026-12-10-vscode.md)).

## What is deliberately out

- **A source-built OS.** Alder derives from a Fedora `bootc` base.
- **A compositor, a toolkit, or a second compositor backend.**
- **Plasma's shell, and a second desktop layout.** One desktop model until 1.0.
- **Alder's own Files, text editor, browser or store.** GNOME's Files and Text Editor, Chrome, Bazaar. Alder writes its own Terminal (#297).
- **Broad hardware support as a promise.** Two or three reference machines are tuned and measured. Others run untuned.
- **Homebrew or any package manager on the host.** Command-line tools live in groves.
- **uutils as a requirement, systemd-homed.** Neither blocks a desktop.
- **A custom Secure Boot chain and sealed boot for the MVP.** Use Fedora's signed shim and kernel. Adopt sealed boot when Fedora ships it.
- **NVIDIA and aarch64 in the MVP.**
- **HDR on by default.** Off until it has been checked on a reference panel.
- **Third-party Qt app theming in the MVP.** Palette, fonts and icons only, later.

## What has and has not been verified

Nothing here has been run on real hardware as an Alder session.

- The independent review ran two small spikes: a GTK 4 layer-shell bar with gtk4-layer-shell on another compositor (sway), and a GPUI layer-shell bar on sway and on KWin 6.8, where KWin placed it at the screen edge and reserved its space. It did **not** run GTK's layer-shell on KWin, a session without `plasmashell`, the window list, an effect or a themed locker. Those are Phase 0's gates.
- `alder-shell-model` has 21 tests (7 properties), including the property that a model rebuilt from one snapshot equals a model that watched the whole history. The property is tested, not proved.
- An earlier image recipe on the same Fedora base built and passed `bootc container lint` with three warnings. The current recipe, with KWin and GTK, has not been built. No image has been installed or booted ([image/README.md](../image/README.md)).
- No budget in the polish programme has been measured.
- The earlier mockups are HTML rendered by a browser and show intent. Design language v3 replaces them.
- Claims about other projects are marked by how they were checked in the [landscape](landscape.md) and in each RFC.
