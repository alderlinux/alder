<p align="center"><img src="design/assets/alder-mark.svg" width="96" height="96" alt="Alder mark: two leaf-shaped strokes meeting in a point, with a copper midrib"></p>

# Alder Linux

**A calm, coherent Linux desktop: one considered design, finished on named hardware, on foundations other people maintain.**

Alder is a desktop operating system for people who build things. One signed
image updates atomically and rolls back with one click. The shell, the motion,
the look from the firmware logo to the desktop, and the tools that make it
feel like one product are Alder's own. The kernel, the compositor and the
toolkit are borrowed from projects that are good at them.

> **Status: pre-alpha (two public ISOs, VMs only).** Two signed pre-alpha ISOs
> have been built, installed offline and encrypted, updated (`bootc upgrade`),
> and rolled back in KVM virtual machines ([second ISO receipt](docs/evidence/first-boot/second-iso-gate.md)).
> Alder's shell (taskbar, launcher, notifications, quick settings, wallpaper, lock
> screen) and core apps (Files, Terminal, Editor, Groves, Welcome) run in the
> image; Settings and Monitor are built and in integration. **Nothing has run on
> real bare-metal hardware yet.** What exists and what has been checked is listed
> under [What is real today](#what-is-real-today), and the plan is the
> [roadmap](docs/roadmap.md).

## The idea

Shipping an operating system is no longer the hard part: a bootable,
atomically updated system can be described as a container image on top of a
maintained base. The desktop is where the work is, and a complete compositor
and a mature toolkit already exist. What is missing on Linux is one
considered design applied end to end, and the finish that comes from tuning
and measuring it on particular machines. That layer is small enough for a
small team, and it is the one Alder writes.

| | |
| --- | --- |
| **Base** | A Fedora [`bootc`](https://bootc-dev.github.io/bootc/) image. Alder maintains a `Containerfile`, a package list and its defaults, not a distribution. |
| **Compositor** | [KWin](https://invent.kde.org/plasma/kwin), unmodified: HDR and colour management, fractional scaling, gestures, screen sharing. Alder runs it without Plasma's shell and extends it through its own extension points. Plasma's session services (power, displays, portals, authentication) stay. |
| **Toolkit** | GTK 4 and libadwaita, from Rust through gtk4-rs and Relm4. The shell's surfaces are layer-shell windows. |
| **What Alder writes** | The shell (taskbar, launcher, notifications, quick settings); KWin effects and scripts, the overview and a window decoration; the lock and login themes; the bridges that carry one set of design tokens into every toolkit; `alder-update` (image and app updates with a rollback you can see); Settings, Welcome and the installer's front end. Rust, except the small QML pieces that live inside KWin and the window decoration, which KWin requires in C++. |
| **Apps** | Alder builds its [core apps](docs/rfcs/2026-12-11-monorepo-and-app-architecture.md) in this repository. Alder Terminal uses GTK 4 and VTE. The [First Boot inventory](docs/evidence/first-boot/desktop-inventory.md) distinguishes apps in the image from development builds and downloads. Third-party apps such as [Bazaar](https://gitlab.gnome.org/World/bazaar) use Flatpak. |
| **Development** | The host is immutable and has no package manager to break. Work happens in **groves**: Ubuntu, Fedora, Arch or Debian environments on rootless Podman. Each has a card in [Groves](apps/groves) with actions to open a terminal or VS Code and to update the grove. **Groves ships first, in the Alder image.** The owner parked Flathub distribution on 11 December 2026 ([#514](https://github.com/alderlinux/alder/issues/514)); the diagram below shows the earlier plan. |
| **Finish** | Two or three reference machines, tuned and measured: text, colour, latency, motion, sound, touchpad. A milestone that misses a budget on them does not close. |

![What Alder builds and what it reuses](design/diagrams/01-build-vs-reuse.svg)

This plan replaced an earlier one, built on COSMIC's compositor and toolkit,
after an independent review on 10 December 2026. The reasons are recorded in
the [rejected RFC](docs/rfcs/2026-12-10-cosmic-platform.md).

## Design

One file of tokens is the source of every colour, radius, size and duration.
[Design language v3](design/v3.md), approved on 10 December 2026: one docked
taskbar with an icon for each app, and the panels that open from it (the
launcher, quick settings, the notification centre), frosted over the
wallpaper, set in Inter, with the light theme as the hero and one dark
theme, warm charcoal. [What each milestone looks like](design/milestones.md) is drawn
image by image, with the points that decide whether it was met. The mockups
are the contract for what ships ([design parity](docs/design-parity.md)).

![The desk in light: a design mockup, not a screenshot](design/mockups/02-desk.png)

*A design mockup. Nothing in this picture runs yet.*

## What is real today

| Piece | State |
| --- | --- |
| [The plan](docs/README.md) | Architecture, roadmap, risks and fourteen draft [RFCs](docs/rfcs/README.md). None accepted yet. |
| [Design](design/README.md) | Design language v3: the tokens (version 3.2), 63 mockups with their sources, the milestone images with 94 acceptance points, marks, wallpapers and icons. Pictures of a design, not of software. |
| [Image recipe](image/README.md) | A development recipe on the same base (Fedora bootc 45, KDE's desktop group, Plasma Login Manager) was built, installed to a disk image and booted in a virtual machine to Plasma's first-boot screen on 10 December 2026. In that form it also passed an update and rollback drill in the virtual machine (A to B and back to A), which found and fixed a way for a staged update to be lost silently. **The recipe in this repository adds to that base and has not been built in this form.** |
| [`alder-shell-model`](crates/alder-shell-model) | The window list, taskbar (pins, grouping, click actions) and pager as a pure model, with 21 tests (7 properties), including the property that a shell rebuilt from a snapshot after a restart shows what one that watched the whole history shows. Tested, not proved. |
| [`alder-kwin`](crates/alder-kwin), [`alder-taskbar`](crates/alder-taskbar) | KWin's window list and virtual desktops as model events, and a GTK 4 layer-shell bar on them. Run in a VM from a built image on 10 December 2026: [Phase 0 gates 1 and 2](docs/kwin-findings.md). |
| [`alder-tokens`](crates/alder-tokens) | The tokens as typed Rust values. |
| A KWin session without Plasma's shell, a GTK taskbar on it | **Gates 1 and 2 passed in a VM on 10 December 2026** ([findings](docs/kwin-findings.md)). Software rendering only; no real GPU or panel. |
| Themed lock and login, a KWin effect, the text lab | Not started. These are the other [Phase 0 gates](docs/roadmap.md#the-five-gates). |
| [Groves](apps/groves) | [First tests on real Podman](apps/groves/docs/status.md). The [image recipe](image/Containerfile) installs Groves natively. Groves has no terminal of its own; "Open terminal" opens a tab in [Alder Terminal](docs/rfcs/2026-12-12-alder-terminal.md), the image's terminal (#377; not yet booted). |

## Repository map

| Path | Contents |
| --- | --- |
| [`crates/`](crates) | The Rust workspace. Every crate declares a [tier and a layer](docs/engineering.md). |
| [`design/`](design/README.md) | `tokens.json`, diagrams, icons, wallpapers, fonts; mockups when v3 lands. |
| [`image/`](image/README.md) | The `Containerfile` that is the operating system, and the files it ships. |
| [`docs/`](docs/README.md) | [Architecture](docs/architecture.md), [roadmap](docs/roadmap.md), [scope and risks](docs/scope-and-risks.md), [landscape](docs/landscape.md), [engineering](docs/engineering.md), [verification](docs/verification.md), [design parity](docs/design-parity.md) and the [RFCs](docs/rfcs/README.md). |
| [`tools/`](tools) | Design tooling: regenerates the token CSS, the icons, the mockups and the diagrams. Not part of the product. |

Planned, created by the issues that first need them: `kwin/` (effects, scripts,
the overview, the decoration) and `session/` (the lock and login themes,
session units).

Related repository:
[`alderlinux/alderlinux.github.io`](https://github.com/alderlinux/alderlinux.github.io)
(the website, [alderlinux.dev](https://alderlinux.dev)).

## Build and check

```sh
cargo test --workspace             # model and token tests
cargo tauten check                 # tauten 2.1.0 MIR effect budgets, structure & protocol checks (tauten.v2.toml)
cargo deny check                   # advisories, licences, sources
podman build -t alder:dev -f image/Containerfile .   # the OS image; not yet built with this package set
```

The toolchain is pinned in [`rust-toolchain.toml`](rust-toolchain.toml).
[CONTRIBUTING.md](CONTRIBUTING.md) has the rest.

## Taking part

Work is tracked in [issues](https://github.com/alderlinux/alder/issues) grouped
into [milestones](https://github.com/alderlinux/alder/milestones) that match
the roadmap's phases. Groves' issues carry the [`app:groves` label](https://github.com/alderlinux/alder/issues?q=is%3Aissue+label%3Aapp%3Agroves). Decisions that are costly to reverse are
[RFCs](docs/rfcs/README.md). Start with [CONTRIBUTING.md](CONTRIBUTING.md) and
[GOVERNANCE.md](GOVERNANCE.md); report vulnerabilities through
[SECURITY.md](SECURITY.md).

## Licences

Alder's code is [GPL-3.0-only](LICENSE). The design tokens and the
`alder-tokens` crate are [MIT](LICENSES/MIT.txt) so that the design language
can be reused. Alder's artwork (the mark, wallpapers, app icons, mockups and
diagrams) is [CC BY-SA 4.0](LICENSES/CC-BY-SA-4.0.txt). Bundled third-party
files keep their own licences: Inter, Fraunces and JetBrains Mono under the
[SIL Open Font License](design/fonts), and the symbolic icons from
[Lucide](https://lucide.dev) under the
[ISC licence](design/assets/symbolic/LICENSE-Lucide.txt). The reasoning is in
the [repository and licensing RFC](docs/rfcs/2026-12-10-repository-and-licensing.md).

Alder is an independent project. It is not affiliated with or endorsed by
the Fedora Project, Red Hat, KDE, GNOME, Google or Microsoft. Fedora, KDE,
GNOME, Chrome and Visual Studio Code are trademarks of their owners.
