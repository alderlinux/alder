---
rfc: "2026-12-10-groves-engine"
title: "Groves engine: Podman's API, Distrobox's container scripts and the Flatpak sandbox"
status: draft
implementation: in-progress
authors: [Claude]
created: 2026-12-10
updated: 2026-12-10
issue: https://github.com/alderlinux/alder/issues/11
milestone: "Phase 0: prove it"
supersedes: []
superseded_by: []
blocked_on:
  - "Spike: create and enter a grove through Podman's API with Distrobox's init script mounted in"
---

# RFC: Groves engine: Podman's API, Distrobox's container scripts and the Flatpak sandbox

## Summary and motivation

[Groves](2026-12-10-groves.md) manages development environments. This RFC decides how: what Groves says to Podman, what runs inside a grove when it first starts, and how the app works from inside a Flatpak sandbox on any distribution.

- **Host side: Podman's REST API over its Unix socket**, through a small typed client Groves owns. Groves never runs the `distrobox` command and does not need it installed.
- **Container side: Distrobox's three scripts at first**, mounted into each grove as Distrobox itself does. Later, Alder's own init program in Rust for the curated images, with the scripts kept as the path for any other image.
- **Sandbox:** the Podman socket and a few narrow paths. Host access is used for two conveniences only.

## Observable behaviour

- Creating a grove shows real progress: bytes of the image pulled, then the first-start steps by name.
- A grove's state changes on its card at the moment it changes, including when it was started or stopped from a terminal.
- CPU and memory per grove are live while it runs.
- Opening a terminal works on any distribution with no host terminal configured: the app has one built in. On Alder the button opens Ghostty.
- `groves enter <name>` in any terminal opens a shell in the grove. Exported apps start through `groves run`.
- Nothing but Podman is needed on the host. If something is missing, the first-run screen names it and offers the fix.
- With Alder's own init, a curated grove's first start takes seconds, not minutes.

## Claims and acceptance tests

The decisions are in the lifecycle machine (claims P1 to P8 in the [Groves RFC](2026-12-10-groves.md)). This RFC adds claims about the engine's boundary:

| Claim | Statement | How |
| --- | --- | --- |
| E1 `spec_is_total` | Every valid grove definition maps to exactly one container specification, and the mapping never fails. | Proved in the kernel over the definition type |
| E2 `spec_matches_reference` | For the same options, the specification Groves sends equals what Distrobox's `create` would pass to Podman, field by field, for the fields in the contract list. | Differential test against a recorded reference |
| E3 `reconcile_is_idempotent` | Reconciling definitions with Podman's report twice gives the same result as once, and never emits a destructive request. | Proved |
| E4 `events_converge` | A model that missed events and then reconciles equals one that saw them all. | Proved, as the window model's snapshot claim |

Assumed: Podman carries out its API as documented. Tested on the real thing: the client against Podman 4.9, 5.x and 6.x in CI; the terminal stream (raw mode, resize, signals, exit codes) with an expect-style suite.

## Design and boundaries

### The client: `groves-podman`

There is no maintained Rust client for Podman's own API. `podman-api` models Podman 4.5 and Podman is at 6.2; `bollard` is active but speaks the Docker-compatible half, which cannot express the `keep-id` user namespace or the annotations a grove needs. Groves needs about a dozen endpoints, so it writes a small typed client for exactly those:

| Need | Endpoint |
| --- | --- |
| Create | `POST /libpod/containers/create` with a specification |
| Pull with progress | `POST /libpod/images/pull`, streamed |
| Start, stop, remove | the container endpoints |
| First-start progress | `GET /libpod/containers/{name}/logs`, followed |
| Enter | `POST /libpod/containers/{name}/exec`, `POST /libpod/exec/{id}/start` and `/resize`. The terminal stream is carried on a hijacked HTTP connection, not a websocket |
| List and watch | list by label, then `GET /libpod/events` |
| Resources | `GET /libpod/containers/stats`, streamed (the per-container endpoint is deprecated) |
| Sizes, inspect, limits | inspect, and update for limits |

The client negotiates the API version, returns typed values and typed errors, and is usable on its own. It is a candidate for a first separate release on crates.io.

The socket is `$XDG_RUNTIME_DIR/podman/podman.sock`, socket-activated by the user's `podman.socket` unit. The unit ships with Podman; no distribution was found that enables it for users by default. On Alder it is preset. Elsewhere Groves detects its absence and offers to enable it.

### The specification of a grove

Distrobox's `create` passes Podman a long, stable list of settings; they map one to one onto Podman's container specification. Groves sends the same: privileged; SELinux label disabled; host IPC, network and PID namespaces; the `keep-id` user namespace; the mounts (the home, `/run/host`, `/dev`, `/sys`, `/tmp`, the user's runtime directory with the Wayland, PipeWire and D-Bus sockets, the host's `hosts` and `resolv.conf`); the `keep_original_groups` annotation; the labels; and the init script as the entry point with its arguments.

The difference from Distrobox's defaults is the home: a grove's own directory, with Projects shared, instead of the whole host home.

The list of fields and arguments Groves relies on is written down as a contract and re-checked against each Distrobox release it bundles (claim E2).

### Inside the grove: reuse first, replace later

What must happen on a grove's first start: create a user matching the host user's name, IDs, home and shell; set up `sudo`; install what a login session needs if the image lacks it; link the host's sockets, fonts, themes and time zone; write the shell profile; keep host name and DNS in step. In Distrobox this is `distrobox-init` (about 3,000 lines of POSIX shell, most of it per-distribution package handling) with two helpers, `distrobox-export` and `distrobox-host-exec`. Distrobox's own rewrite in Go keeps these three scripts and mounts them into every container.

| Option | For | Against |
| --- | --- | --- |
| **A. Bundle Distrobox's three scripts** and mount them into each grove | Any image works from the first release. Years of per-distribution fixes for free. Groves are real Distrobox boxes, so `distrobox enter` works on them and existing boxes can be adopted | Licence (below). Their arguments are not a promised interface: pin a version. They must sit at a path that never moves |
| **B. Alder's own init in Rust**, for curated images that already contain `sudo` and a shell environment | First start in seconds, exact progress, all Rust, the Tauten profile applies | Only for images Alder curates |
| C. Alder's own init for any image | Independence | Thousands of lines of the least interesting code in the project |

**Decided direction: A for the first release, B added behind it for the curated images, never C.** "Use another image…" always falls back to A.

**Where the scripts live.** DistroShelf bundles Distrobox and suffers stale mount paths when the app updates, because containers keep the old path. Groves copies the pinned scripts to a stable, versioned location under the user's data directory and mounts them from there; a grove keeps the version it was created with until it is reset.

**Licence.** The three scripts carry `SPDX-License-Identifier: GPL-3.0-only` (read in `distrobox-init` on the legacy branch, 10 December 2026). Groves is GPL-3.0-only, the same licence, so bundling them unmodified with their notices is straightforward. They are mounted into a container and run as separate programs. Not checked by a lawyer.

### Exporting apps and commands

Distrobox exports from inside the box, writing into the host home. Groves does it from the host side: it reads the grove's desktop entries through the API and writes the host entry itself, with `Exec=` pointing at `groves run`. That removes the need for the grove to write into the host home.

### Updates

Run the distribution's own upgrade inside the grove through exec, for the four package managers of the curated set, parsing progress where the output allows and showing a plain bar where it does not.

### Running as a Flatpak

| Need | How |
| --- | --- |
| Reach Podman | `--filesystem=xdg-run/podman`. Not a flagged permission; the Pods app ships with it |
| A terminal in a grove | An embedded terminal (VTE) fed by the exec stream. Works everywhere with no host access |
| The host's terminal | `flatpak-spawn --host <terminal> … groves enter <name>`. Needs `--talk-name=org.freedesktop.Flatpak`. On Alder the terminal is Ghostty; elsewhere `xdg-terminal-exec`, then a table of known terminals, then the user's choice |
| `groves enter` from the host | `flatpak run --command=groves dev.alderlinux.Groves enter <name>`. No host binary to install |
| VS Code attached | `flatpak-spawn --host code --folder-uri vscode-remote://attached-container+<hex>/<path>` ([VS Code RFC](2026-12-10-vscode.md)). Supported on Alder; best effort elsewhere |
| Exported entries | `--filesystem=xdg-data/applications:create` and the icons directory |
| Groves' own homes | `--filesystem=~/Groves:create` |

Flathub accepts apps that depend on host components case by case, and host-spawn access draws a linter warning. BoxBuddy, DistroShelf, Kontainer and Podman Desktop are all published with it. Groves has a better case: its core needs only the Podman socket, and host spawn is for two conveniences.

### What varies across distributions

Each needs a diagnosis screen, not a failure: Podman's version (the client is tested against 4.9, 5.x and 6.x); subordinate user and group ID ranges; cgroup controllers delegated to the user session, which stats and limits need; SELinux or AppArmor; the terminal and the editor; Podman absent or only Docker present. Docker is not supported, and Groves says so.

### On Alder

The image presets the user's `podman.socket`, delegates `cpu` and `cpuset` to user sessions, preinstalls Groves, and configures Ghostty and VS Code. The shell consumes Groves' D-Bus interface (`dev.alderlinux.Groves1`): the list of groves and their states, "open terminal in", "open editor in", and which grove a window belongs to.

## What was checked

By the independent review on 10 December 2026, by reading sources. **Nothing here was run.**

- Podman 6.2.1 is current. The endpoints above exist in Podman's API server source; exec uses connection hijacking; image pull streams progress.
- Distrobox: stable 1.8.2.6; 2.0.0-rc.5 is a rewrite in Go that still runs the `podman` command and still mounts the three shell scripts. Its `create` flags were read from the legacy branch.
- `podman-api` 0.11.0 targets the 4.5.1 API; `bollard` 0.22.0 is active and Docker-compatible only.
- Existing front ends: BoxBuddy, DistroShelf and Kontainer run `distrobox`; Pods uses Podman's socket and has no notion of a development box.
- Flathub's requirements and linter text, and the permissions of the four published apps.

**Not verified:** whether any distribution enables the user's Podman socket by default; the exact container-name encoding VS Code expects (two forms circulate); rootless stats and limits outside Fedora; NVIDIA through the API; that `flatpak run --command=…` gives an interactive shell a good enough terminal; Flathub reviewers' current stance on host-spawn for a new app.

## Compatibility and reversibility

The `Engine` port in `groves-core` is the seam: the client, the scripts and the init program can each change behind it. A grove created under option A keeps working when option B arrives; reset moves it to the new init if its image is curated. The bundled Distrobox version is pinned and bumped by a reviewed change with the contract test.

## Alternatives

| Alternative | Verdict |
| --- | --- |
| Run the `distrobox` command | The earlier draft. Rejected: no events, no progress, a host dependency and version skew. |
| Run the `podman` command and parse JSON | Simpler than a client and what Distrobox does. No event or exec stream without a subprocess per stream; still a wrapper. Kept as a fallback where the socket cannot be enabled. |
| `bollard` over the Docker-compatible API | Cannot express `keep-id` or the annotations. |
| Depend on `podman-api` | Two major versions behind; one maintainer. |
| Toolbx's images only, no scripts | Loses "any image". Toolbx's images are good candidates for the curated set under option B. |

## Evidence and rollout

1. **Spike** (blocks this RFC): create, start and enter a grove through the API with the init script mounted in; a terminal stream with resize.
2. `groves-podman` with its suite against three Podman versions.
3. The specification mapping with claims E1 and E2.
4. Reconciliation and events with E3 and E4.
5. The Flatpak manifest and the diagnosis screens; submission to Flathub; domain verification for `dev.alderlinux.Groves`.
6. After 0.1: export from the host side, VS Code, `groves-init`, limits.

Tracked in [`app:groves` issues](https://github.com/alderlinux/alder/issues?q=is%3Aissue+label%3Aapp%3Agroves).

## Unresolved questions

1. Does the specification need anything Podman's API cannot express that the command line can?
2. How does Groves copy the terminal stream fast enough for a full-screen program, and what does VTE cost in the sandbox?
3. Which images does option B start with: Toolbx's, or images Alder builds?
4. Should `groves-podman` be published separately, and under which licence?
5. Rootful groves and init systems inside groves: never, or later?

## Decision log

2026-12-10: Owner, after the independent review: Groves talks to Podman's REST API directly and never runs the `distrobox` command; it reuses Distrobox's container-side scripts at first (GPL-3.0, so the licensing must fit), adopts existing Distrobox boxes, and later gains its own Rust init for curated images. It ships as a Flatpak on Flathub, app ID `dev.alderlinux.Groves`.

2026-12-10: Checked: the scripts are GPL-3.0-only, the licence already proposed for Alder's code.

2026-12-10: This text drafted. Not yet accepted.

2026-12-27: Option B (static Rust `groves-init` for curated images, dropping `distrobox-init` runtime reliance and GitHub `host-spawn` downloads) is specified in detail in draft [groves-init](2026-12-27-groves-init.md).
