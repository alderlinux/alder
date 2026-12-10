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
- crun hosts. Adoption of a real Distrobox box (covered by unit tests only).

## Known gaps against the design
- No embedded terminal, exported apps, Images page, history, sparklines, or change-limits UI.
- Pull progress shows steps only: libpod's stream has no byte counts.
- Default-for-new-tabs is held in memory only.
- Curated image names are unverified (owner decision).

## Found by the first CI run (10 December 2026)
- **Podman 4.9: creating a grove fails.** Ubuntu 24.04's Podman 4.9.3 rejects the container
  specification ("unknown option specified: size"): it does not accept `keep-id:size=65536` for the
  user namespace. The code still names 4.9 as the oldest supported Podman; that is not true today.
  Either the option is left out on old Podman or the minimum becomes 5.x. Until that is decided the
  e2e job runs on Ubuntu 26.04 (Podman 5.7.0).
- cargo-tauten is not on crates.io; CI now uses the pinned 0.9.1 release, while the workspace was
  developed against a local 0.10.0.
- `flatpak/cargo-sources.json` did not exist, so the Flatpak job could not start. It is generated
  now. The manifest's GNOME 49 runtime reached end of life in October 2026 and needs moving to a
  supported one.
