# Flathub submission checklist

**Not submitted.** Opening a pull request on flathub/flathub is outward-facing; the owner decides.
Everything below is ready to do once they say so. Status as of 10 December 2026.

## Ready

- [x] Manifest `flatpak/dev.alderlinux.Groves.yaml` (GNOME 51 runtime, `rust-stable` extension,
      VTE, simdutf and fast_float built in the manifest), builds with `flatpak-builder` locally.
- [x] `flatpak-builder-lint manifest` and `builddir`: one warning, `finish-args-flatpak-spawn-access` (see below), and
      one error, `appstream-missing-screenshots`, which stays until the `v0.1.0` tag exists (the screenshot
      URLs point at it) and is re-run then.
- [x] Metainfo with name, summary, description, OARS, branding colours, screenshots, releases,
      `provides` (binary, D-Bus name); `appstreamcli validate --pedantic` clean offline.
- [x] Design v3 icon (scalable SVG), desktop file, D-Bus service file and interface description.
- [x] `cargo-sources.json` in step with `Cargo.lock` (checked in CI).
- [x] Licence: GPL-3.0-only (project); Inter and JetBrains Mono under OFL, shipped with their texts.

## Before the pull request

- [ ] **Tag** `v0.1.0` and point the metainfo screenshots at it (they already use that tag); check
      each URL loads, then run `appstreamcli validate` with the network on.
- [ ] **Source for Flathub.** The Flathub copy of the manifest replaces `type: dir, path: ..` with
      `type: git, url: https://github.com/alderlinux/groves, tag: v0.1.0, commit: <sha>`, and carries
      `cargo-sources.json` next to it. Run `flatpak-builder-lint manifest` and `repo` on that copy.
- [ ] **App ID.** `dev.alderlinux.Groves` needs the `alderlinux.dev` domain to be verifiable:
      `https://alderlinux.dev/.well-known/org.flathub.VerifiedApps.txt` with the login token Flathub
      shows after the app is accepted. The owner must control that domain.
- [ ] **Real-desktop check.** Run the installed Flatpak on a desktop with a host terminal, VS Code and
      a host Podman, and confirm: Open terminal (Ghostty / xdg-terminal-exec), Open VS Code,
      exported apps appear in the launcher. Only the built-in terminal and `groves run` have been
      checked inside the sandbox so far.
- [ ] Reviewer-facing text for the PR description (below).

## Permissions to justify (finish-args)

| Argument | Why | Narrower option |
|---|---|---|
| `--filesystem=xdg-run/podman` | The user's Podman socket; the app's whole job | none |
| `--filesystem=~/Groves:create`, `~/Projects:create` | Each grove's home and the shared projects folder | none, user data |
| `--talk-name=org.freedesktop.Flatpak` | Open the host terminal and VS Code in a grove; turn on `podman.socket` | The built-in terminal and `groves enter` need none; this is for the host-terminal convenience (BoxBuddy, DistroShelf and Podman Desktop do the same, with the same linter warning) |
| `--filesystem=xdg-data/applications:create`, `xdg-data/icons:create` | Exported apps write a launcher entry and icon; only files Groves wrote are changed or removed | BoxBuddy asks for the whole home folder; these are create-only on two folders |
| `--filesystem=~/.local/bin:create` | Exported commands write a small wrapper script | Most likely to be questioned. If refused, drop it: command export is then unavailable, app export is not affected |
| `--share=ipc`, `--socket=wayland`, `--socket=fallback-x11`, `--device=dri` | Display | none |

Linter exception to request: `finish-args-flatpak-spawn-access` (an `exceptions` entry in
`flathub/flatpak-builder-lint` with the reason above).

## Text for the pull request

> Groves manages development containers ("groves") through the user's rootless Podman socket, with
> a GTK4/libadwaita UI. Boxes made by Distrobox are adopted and never changed. `org.freedesktop.Flatpak`
> is used only to open the host terminal or VS Code in a grove and to enable `podman.socket`; the
> built-in terminal needs neither. Exports need create-only access to two data folders and
> `~/.local/bin`. VTE and its dependencies are built in the manifest because the GNOME runtime does
> not ship VTE for GTK4.

## After acceptance

- [ ] Accept the invitation to the new `flathub/dev.alderlinux.Groves` repository; enable two-factor.
- [ ] Verify the app ID domain.
- [ ] Add `x-checker-data` to simdutf and fast_float (only VTE has it now) so the update bot covers them.
