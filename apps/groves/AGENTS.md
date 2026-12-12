# AGENTS.md: working agreements for Groves

Groves is the Alder project's app for development environments: each grove is
a rootless Podman container shown as a card. It is a standalone GTK 4 and
libadwaita app in Rust, shipped only as part of Alder Linux (not on Flathub: owner decision, 11 December 2026). **Status: a first vertical slice** (see docs/status.md for what was run
and what was not). Say exactly which of the two applies wherever it matters.

Read first: [README.md](README.md), [docs/design.md](docs/design.md), the
[Groves RFC](https://github.com/alderlinux/alder/blob/main/docs/rfcs/2026-12-10-groves.md),
the [Groves engine RFC](https://github.com/alderlinux/alder/blob/main/docs/rfcs/2026-12-10-groves-engine.md)
and Alder's [engineering](https://github.com/alderlinux/alder/blob/main/docs/engineering.md)
and [governance](https://github.com/alderlinux/alder/blob/main/GOVERNANCE.md)
documents, which apply here unchanged.

## Standing decisions (owner)

These are settled. Do not reopen them in a pull request; propose a change as
an RFC in Alder's registry.

- **The words:** the app is Groves; one environment is a grove; its identity
  is a `GroveId`; its own home is `~/Groves/<name>`.
- **Podman's API, directly.** Groves talks to the user's Podman socket. It
  never runs the `distrobox` command and never parses a command's output for
  state.
- **Distrobox's container-side scripts first, an own init later.** The
  scripts are bundled at a pinned version, mounted from a stable, versioned
  location, and keep their GPL-3.0-only notices. An init program in Rust
  follows, for the curated images only.
- **Existing Distrobox boxes are adopted and never changed.**
- **GTK 4 and libadwaita, through gtk4-rs and Relm4.** The terminal is
  embedded, so the app works with no host terminal.
- **It ships only with Alder**, installed natively (unsandboxed) in the image; Flathub is parked.
  On other desktops it looks like a libadwaita app in the user's theme, with
  Alder's accent and type where libadwaita allows. Podman is the only engine;
  Docker is not supported, and the app says so plainly.
- **The mockups are the contract**, as in Alder. Design language v3 was
  approved on 10 December 2026: [docs/design.md](docs/design.md) is the
  specification and [docs/design/](docs/design) holds its images, copied from
  Alder's repository. An issue that builds a surface links its image. 0.1
  is the cards of the full design, not the plain list the design also draws
  for it (owner, 10 December 2026); Open VS Code is best effort in 0.1.

## Engineering

- **Tiers and layers**, as in Alder: `kernel → domain → model → adapter → ui →
  app → tools`. Every crate declares its Tauten tier and layer in the change
  that adds it.
- **Decisions are pure.** The lifecycle (`step(state, event) -> (state,
  command)`), reconciliation with what Podman reports, the container
  specification and every plan are total functions in `groves-kernel` or
  sans-IO code in `groves-core`. HTTP, D-Bus, the clock, the filesystem and
  GTK reach them only as parameters and events.
- **Requests are typed.** A name, an image reference and a path are never
  interpolated into a shell string. `GroveId`, `GroveName`, `ImageRef` and
  `ImageDigest` are newtypes parsed at the edge.
- **Destructive requests need a permit.** Removing a container, and
  separately moving a home to the Trash, each take a confirmation value that
  only the dialog can construct.
- **Claims first.** P1 to P8 and E1 to E4 in the RFCs are stated before the
  code they are about is wired in. Say exactly what was proved, what was
  tested and what was not run; never round up.
- **Presentation presents.** A GTK component maps a view model to widgets and
  events to messages, keeps no state it cannot rebuild, and decides nothing.
  The card offers exactly the actions the machine accepts.
- **`cargo tauten check` and `cargo deny check` pass** before a task is
  reported done. The baseline starts empty and stays empty.
- **Test against real Podman**: 4.9, 5.x and 6.x, on each supported
  distribution, in CI.

## The Flatpak

- Every permission in the manifest has a sentence saying why, in the manifest
  and in the README. A new permission is a reviewed change.
- The definition format and the D-Bus interface (`dev.alderlinux.Groves1`)
  are promises from the first release. A change to either is an RFC.

## Work, issues and RFCs

- All work is a GitHub issue in a milestone. A commit names its issue
  (`Refs #N`, `Closes #N` on the last).
- RFCs live in `alderlinux/alder` under `docs/rfcs/`. **Only the owner
  accepts or rejects one.**
- **Upstream first.** A defect in Podman, Distrobox, Flatpak, GTK or VTE is
  reported and fixed there.

## This is a public repository

Never commit personal details, private paths, tokens or internal notes. Use
example data in fixtures. Do not put personal or project-private details in
requests to outside services.
