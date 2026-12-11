# Flathub submission: parked

**Parked on 11 December 2026. Groves will not be published on Flathub.** Flathub's generative-AI
policy does not allow AI-written manifests or AI-written submission pull requests, and this
project's code and packaging are written with AI assistance. The owner's decision: "it is Alder only
now". Groves ships as part of Alder Linux, installed natively in the image.

Nothing here is to be submitted. The Flatpak manifest in `flatpak/` stays as a way to build and test
Groves in a sandbox locally and in CI; it is not a distribution channel. If the decision changes, the
permissions table in `docs/design.md` and the history of this file explain what a submission needs.

## Permissions the sandboxed build asks for (for local use)

| Argument | Why |
|---|---|
| `--filesystem=xdg-run/podman` | The user's Podman socket; the app's whole job |
| `--filesystem=~/Groves:create`, `~/Projects:create` | Each grove's home and the shared projects folder |
| `--talk-name=org.freedesktop.Flatpak` | Open the host terminal and VS Code in a grove; turn on `podman.socket` |
| `--filesystem=xdg-data/applications:create`, `xdg-data/icons:create`, `~/.local/bin:create` | Exported apps and commands |
| `--share=ipc`, `--socket=wayland`, `--socket=fallback-x11`, `--device=dri` | Display |

On Alder none of this applies: Groves runs unsandboxed from `/usr/bin/groves`.
