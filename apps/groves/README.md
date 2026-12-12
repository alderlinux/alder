# Groves

**Development environments as a product: each one a card, with a terminal, an editor and an update button.**

A grove is its own Linux (Ubuntu, Fedora, Arch, Debian or any image) in a rootless Podman container, with its own packages and, by default, its own home under `~/Groves/<name>`. Groves is the app that looks after them: create one from a short list, open a terminal or VS Code in it, see its state as it changes, update it, rebuild it without losing your work, delete it.

Groves is made by the [Alder project](https://github.com/alderlinux/alder) and runs on any Linux distribution with Podman. It ships as part of Alder Linux (installed in the image, `/usr/bin/groves`); it is not published on Flathub (owner decision, 11 December 2026), and elsewhere it builds from source.

> **Status: a first vertical slice, not a release.** The workspace, the lifecycle machine, the Podman client, the container specification, reconciliation, the GTK 4 and libadwaita app (cards, detail, create, update, delete, diagnosis) and the Flatpak manifest exist and have been run against a real rootless Podman 5.7 with Distrobox 1.8.2.6's scripts. Alder's image installs it natively; Flathub is not a target. What was run and what was not is listed in [docs/status.md](docs/status.md).

## Build and run

```console
$ systemctl --user enable --now podman.socket     # Groves talks to this socket
$ cargo run -p groves                             # the app
$ groves enter <name>                             # a shell in a grove (runs `podman exec`)
$ cargo test --workspace                          # unit, property and recorded-fixture tests
$ cargo test -p groves-engine -- --ignored        # a real grove, against real Podman and the network
$ cargo tauten check && cargo deny check          # the house checks
$ cargo run -p groves-xtask -- css --check        # the stylesheet matches data/design/tokens.json
```

GTK 4.12 or newer and libadwaita 1.5 or newer, with their development files, are needed to build.

## Why another container app

The existing front ends for Distrobox run its command and read its output, so they cannot show live state, real progress or resources. Groves is an application in its own right:

- It talks to **Podman's API** over the user's socket. It never runs the `distrobox` command. A grove started or stopped from a terminal changes its card at that moment.
- It has a **terminal built in**, so "Open terminal" works on any desktop without configuration.
- Inside a grove it reuses **Distrobox's first-start scripts** at first, so any image works and boxes you already have appear as cards and are never changed. Later, its own init program starts the curated images in seconds.
- Its decisions (what a reset keeps, what a delete needs, which actions a state allows) are a small state machine with **claims that are proved**, not hoped for. Resetting a grove never deletes your home.

## The plan

| Release | What it does |
| --- | --- |
| **0.1**, first release (in the Alder image) | Create a grove from the curated list or any image; open it in the desk's terminal; the seven states; update; delete; adopt existing Distrobox boxes; plain diagnosis screens when Podman is missing or misconfigured |
| **1.0** | Export apps to the host; open VS Code attached; a fast init of its own for curated images; reset and recovery; resource limits; translations; an accessibility pass |

The estimate, from an independent review and with no measurement behind it: three to four months for one experienced engineer to 0.1.

## Documents

| Read | What it answers |
| --- | --- |
| [Design specification](docs/design.md) | The words, the card, the seven states and their transitions, the flows, the keys |
| [RFC: Groves](https://github.com/alderlinux/alder/blob/main/docs/rfcs/2026-12-10-groves.md) | The product, its claims and its rollout |
| [RFC: Groves engine](https://github.com/alderlinux/alder/blob/main/docs/rfcs/2026-12-10-groves-engine.md) | Podman's API, Distrobox's container scripts, the Flatpak sandbox |
| [Engineering](https://github.com/alderlinux/alder/blob/main/docs/engineering.md) | The tiers, layers and checks this workspace follows |
| [AGENTS.md](AGENTS.md) | Working agreements for contributors and agents |

RFCs for Groves live in Alder's registry, so the project has one record of decisions.

## Layout

| Crate | Tauten tier, layer | Holds |
| --- | --- | --- |
| `groves-kernel` | kernel, kernel | `GroveId`, `GroveName`, `ImageRef`, `ImageDigest`; the lifecycle `step`; the actions a state offers. `no_std`, no dependencies |
| `groves-core` | core, domain | Podman's wire types, the definition file, the curated list, the container specification, reconciliation, honest stats, update commands, launch requests, the card view model |
| `groves-podman` | edge, adapter | A typed client for Podman's libpod API over the Unix socket |
| `groves-engine` | edge, adapter | Create, update, stop, remove against Podman; the bundled Distrobox scripts; the definition store; terminal and VS Code launch |
| `groves-ui` | edge, ui | GTK 4, libadwaita and Relm4: the window, cards, detail, dialogs, the generated stylesheet |
| `groves` | edge, app | The binary: the app and `groves enter` |
| `groves-xtask` | edge, tools | Generates the stylesheets from `data/design/tokens.json` |
| `groves-init` | edge | Later: the init program for curated images |

## The Flatpak and its permissions

`flatpak/dev.alderlinux.Groves.yaml`. Each permission, and why:

| Permission | Why |
| --- | --- |
| `--filesystem=xdg-run/podman` | Reach the user's Podman socket. The core of the app |
| `--filesystem=~/Groves:create` | Each grove's own home, `~/Groves/<name>` |
| `--filesystem=~/Projects:create` | `~/Projects` is shared into every grove; created if missing |
| `--talk-name=org.freedesktop.Flatpak` | Host spawn: open the host's terminal or VS Code in a grove; turn on `podman.socket` when asked |
| `--socket=wayland`, `--socket=fallback-x11`, `--share=ipc`, `--device=dri` | Display |

No network permission: Podman pulls images. Exporting apps to the host (`xdg-data/applications:create`) is not requested until that feature exists.

## Taking part

Work is tracked in [issues](https://github.com/alderlinux/alder/issues?q=is%3Aissue+label%3Aapp%3Agroves) grouped into [milestones](https://github.com/alderlinux/alder/milestones). The rules are Alder's: [governance](https://github.com/alderlinux/alder/blob/main/GOVERNANCE.md), [contributing](https://github.com/alderlinux/alder/blob/main/CONTRIBUTING.md). Report vulnerabilities through [SECURITY.md](SECURITY.md).

## Licences

Groves is [GPL-3.0-only](LICENSE). It will bundle Distrobox's container-side scripts, which are GPL-3.0-only and keep their notices. The design tokens it copies from Alder are [MIT](LICENSES/MIT.txt), and Alder's artwork is [CC BY-SA 4.0](LICENSES/CC-BY-SA-4.0.txt). Whether the Podman client crate is offered under a permissive licence for reuse is an open question for the owner.

Groves is an independent project. It is not affiliated with or endorsed by the Podman or Distrobox projects, Red Hat, Microsoft or any distribution it can run. Their names are trademarks of their owners.
