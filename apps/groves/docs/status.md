# Status of the first vertical slice

## Run against real rootless Podman 5.7 (Distrobox 1.8.2.6 scripts)
- Create from the UI path (pull, create, start, setup marker) for Ubuntu 24.04, Fedora 42, Alpine 3.21, Debian 13-slim.
- `cargo test -p groves-engine -- --ignored`: create, setup, host user inside, update, stop/start, stats, remove (alpine:3.21).
- Update check and update, stop, start, delete, error on a missing image, first-run screen.
- `groves enter <name>` and `groves run <name> -- cmd`: over Podman's socket (interactive exec with a terminal on a hijacked connection), as the host user, in `~/Projects`; they need no `podman` program, so they work inside the Flatpak sandbox. Tested with an empty `PATH`.

## Tested without Podman
- Lifecycle machine: property tests P1 to P8 (not machine-proved).
- Podman client: recorded fixtures against a fake Unix socket.
- Container specification, reconciliation, stats, update parsers, view models.

## The 0.1 exit test (#36), run on 10 December 2026

**Historical result, not passed.** This partial run (now [#533](https://github.com/alderlinux/alder/issues/533)) satisfies neither the native Alder test nor the five-host portability check in the [working test plan](../../../docs/roadmap.md#groves-01-working-test-plan).

One host only: Ubuntu 24.04 userland on WSL2, Podman 5.7.0, Groves 0.1.0 built locally from `main`
with `flatpak-builder` (Groves is not published on Flathub: owner decision, 11 December 2026). The other four hosts of
the test (Fedora Workstation, Fedora Silverblue, Arch, Debian) are **not run**.

| Line | Result |
|---|---|
| Install from Flathub | Not applicable: parked, Groves ships in the Alder image. Local `flatpak-builder --user --install` builds and installs a sandboxed copy. |
| Create an Ubuntu grove and watch real progress | Pass. The card shows the apt output line by line with a moving bar. Found a bug: a puller line with a line break overlapped the card's title; fixed in #64. |
| Open a terminal, install a compiler | Pass through `groves run` inside the sandbox: `sudo apt-get install gcc`, `gcc 13.3.0`. The built-in terminal window was shown earlier (PR #59), not re-driven here. |
| Close the app and reopen to the same state | Pass. The app was closed while the grove was still being set up; the container finished, and the reopened app showed it Running with its disk, memory and 2 updates. |
| Stop from a host terminal; the card follows | Pass, read through the D-Bus `List` of the running Flatpak (state `stopped`, then `running` after `podman start`), not by looking at the card. |
| Adopt an existing Distrobox box without changing it | **Not run with a real box.** Running Distrobox's own `distrobox-create` was blocked in this session. Covered by the e2e test, which adopts a container with Distrobox's labels and checks its image, labels and command are unchanged. |
| Delete; home in the Trash only when asked | Partly. Delete removed the container and left the home folder (`~/Groves/<name>`) with its files, as the default. The "move the home to the Trash" choice was not exercised. |

The parity review against the mockups is `docs/parity.md`. Whether this matches what the owner means by 0.1 (#1) is
still the owner's decision.

## Run in the Flatpak (GNOME 51 runtime, built locally with flatpak-builder 1.4.8)
- `flatpak-builder --user --install` builds VTE, simdutf, fast_float and Groves; the installed app starts,
  `groves run` works inside the sandbox with no `podman` program, and the built-in terminal (VTE fed by an
  exec over the socket) opens, runs a shell as the host user and draws colours, with no host-spawn use.

## Not run
- Ghostty, xdg-terminal-exec and VS Code launch paths (none installed here). VS Code is best effort:
  `code --folder-uri vscode-remote://attached-container+...` when `code` is on the host's path, else
  `xdg-open vscode://vscode-remote/attached-container+...`. Neither has been seen opening a window.
- crun hosts. A box made by the real Distrobox script (the e2e test adopts a container carrying
  Distrobox's labels and checks nothing about it changes).

## Known gaps against the design
- Pull progress shows steps ("layer 3: sha256...") only: libpod's stream has no byte counts and no
  total number of layers, so no percentage or "layer k of n" (see rfc-pull-progress.md).
- Exported apps need `xdg-data/applications:create`, `xdg-data/icons:create` and `~/.local/bin:create`
  in the Flatpak; seen working unsandboxed, not yet inside the sandbox on a real host desktop.
- Curated image names are unverified (owner decision).

## Found by the first CI run (10 December 2026)
- **Podman 4.9: creating a grove failed** ("unknown option specified: size"): `keep-id:size=` came
  with Podman 5.4.0. Fixed in #16: the engine reads the version from `/version` and sends plain
  `keep-id` before 5.4 (`KeepId` in groves-core). The e2e job runs on Ubuntu 24.04 (4.9) and 26.04 (5.7).
- cargo-tauten is not on crates.io; CI now uses the pinned 0.9.1 release, while the workspace was
  developed against a local 0.10.0.
- `flatpak/cargo-sources.json` did not exist, so the Flatpak job could not start. It is generated
  now. The manifest's GNOME 49 runtime reached end of life in October 2026 and needs moving to a
  supported one.
