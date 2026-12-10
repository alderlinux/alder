# Status of the first vertical slice

## Run against real rootless Podman 5.7 (Distrobox 1.8.2.6 scripts)
- Create from the UI path (pull, create, start, setup marker) for Ubuntu 24.04, Fedora 42, Alpine 3.21, Debian 13-slim.
- `cargo test -p groves-engine -- --ignored`: create, setup, host user inside, update, stop/start, stats, remove (alpine:3.21).
- Update check and update, stop, start, delete, error on a missing image, first-run screen.
- `groves enter <name>`: a shell as the host user, in the grove's home, in `~/Projects`.

## Tested without Podman
- Lifecycle machine: property tests P1 to P8 (not machine-proved).
- Podman client: recorded fixtures against a fake Unix socket.
- Container specification, reconciliation, stats, update parsers, view models.

## Not run
- Flatpak build (flatpak-builder is not installed; `flatpak/cargo-sources.json` is not generated).
- Ghostty, xdg-terminal-exec and VS Code launch paths (none installed here).
- Podman 4.9 and crun hosts. Adoption of a real Distrobox box (covered by unit tests only).

## Known gaps against the design
- No embedded terminal, exported apps, Images page, history, sparklines, or change-limits UI.
- Pull progress shows steps only: libpod's stream has no byte counts.
- Default-for-new-tabs is held in memory only.
- Curated image names are unverified (owner decision).
