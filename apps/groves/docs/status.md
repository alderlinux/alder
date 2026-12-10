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
