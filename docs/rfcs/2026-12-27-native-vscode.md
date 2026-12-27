---
rfc: "2026-12-27-native-vscode"
title: "Native VS Code in user space, without Flatpak or a Podman shim"
status: draft
implementation: not-started
authors:
  - Gemini
created: 2026-12-27
updated: 2026-12-27
issue: https://github.com/alderlinux/alder/issues/1520
milestone: "M1: alpha, the author lives in it"
supersedes: []
superseded_by: []
blocked_on:
  - "Owner: accept native tarball VS Code as the default in place of the community Flatpak draft (2026-12-10-vscode)"
  - "Owner: confirm whether first-run install runs automatically in the background like Flatpak preinstall, or only after user consent in Welcome (question 1)"
---

# RFC: Native VS Code in user space, without Flatpak or a Podman shim

When accepted, this RFC supersedes the Flatpak route (Option B) proposed in the draft [VS Code RFC](2026-12-10-vscode.md) and adopts its Option E: Microsoft's official Linux tarball installed into the user's home directory, with no Flatpak sandbox and no `flatpak-spawn` Podman shim.

## Summary and motivation

Today Alder installs VS Code through the community Flathub package `com.visualstudio.code` (`image/rootfs/usr/share/flatpak/preinstall.d/alder.preinstall`) and ships `/usr/bin/code` as `exec flatpak run com.visualstudio.code "$@"`. Because the Flatpak is sandboxed and lacks a host `docker` binary, Groves has to work around it in `crates/adapters/groves-engine/src/vscode.rs`: writing a `~/.local/share/groves/bin/docker` shell shim that runs `flatpak-spawn --host podman "$@"` and mutating Flatpak's per-app `PATH` overrides before Microsoft's Dev Containers extension can attach to a grove.

That workaround creates the exact fragile Linux developer experience Alder is trying to eliminate:

1. **Unnecessary indirection for an IDE.** A developer's editor needs host Podman, SSH agents, git credentials, host sockets, and clean Wayland/keyring integration. Fighting a Flatpak sandbox with `flatpak-spawn` wrappers and override files introduces breakage across VS Code and Flatpak updates.
2. **Host-side Podman compatibility is already built into Alder.** `image/Containerfile` already installs `podman-docker` (providing `/usr/bin/docker` backed by Podman), ships `/etc/containers/nodocker`, and enables `podman.socket` globally. An unsandboxed VS Code reaches Podman natively with zero shim.
3. **Groves already handles non-Flatpak VS Code.** `crates/adapters/groves-engine/src/vscode.rs` already skips shim creation when `flatpak == false`, already reads `~/.vscode/extensions/extensions.json`, and already tests this path (`a_vs_code_that_is_not_the_flatpak_needs_no_shim`).
4. **Redistribution stays strictly clean.** Downloading Microsoft's official Linux `.tar.gz` directly from Microsoft on the user's machine into `~/.local/share/vscode` keeps Microsoft's binaries and extensions completely out of `/usr` and the signed OS image SBOM, preserving standing rule H of [redistribution.md](../redistribution.md).

Outside this RFC: VSCodium as an optional secondary choice, the `vscode-remote://attached-container+...` URI contract in `groves-core::launch` (unchanged), and the Alder colour theme bridge.

## Observable behaviour

**The OS image contains no Microsoft binary, repository, or extension.**

**Install.** On first run (or when the user clicks Install in Welcome, per question 1), a per-user service fetches Microsoft's official stable Linux archive (`linux-x64`, or `linux-arm64` on aarch64) directly from `update.code.visualstudio.com`, verifies its SHA-256 against Microsoft's metadata API, unpacks it into a staging directory on the same filesystem, and atomically swaps it into `~/.local/share/vscode`. It writes `~/.local/share/applications/code.desktop` and `code-url-handler.desktop` and links `~/.local/bin/code`.

**Updates.** Linux `.tar.gz` builds of VS Code do not self-update in-place. A per-user systemd timer (`alder-vscode-update.timer`), governed by `alder-download-rules` (no downloads offline, on metered connections, or on low battery), checks Microsoft's stable metadata endpoint once daily. When a newer commit hash is published, it downloads and verifies the archive into a sibling directory and atomically swaps `~/.local/share/vscode` (keeping the previous tree until the swap finishes and never touching `~/.config/Code` or `~/.vscode`). If VS Code is currently running, the swap stages cleanly so the next launch uses the new version (or waits until exit; see question 2).

**Launching & groves.**
- `/usr/bin/code` dispatches to `${XDG_DATA_HOME:-$HOME/.local/share}/vscode/bin/code` with `XDG_CURRENT_DESKTOP=Alder:GNOME` (so Electron uses `gnome-keyring` via libsecret instead of falling back to basic/plaintext secret storage).
- Clicking **Open in VS Code** in Groves, Files, or Editor opens native VS Code attached to the grove. On the first attach, Groves asks consent to install only the Dev Containers extension (`code --install-extension ms-vscode-remote.remote-containers`)—no Podman shim and no Flatpak override are written or mentioned in the dialog.
- Removing `~/.local/share/vscode` (and its desktop files) cleanly uninstalls VS Code; Groves shows its unavailable/install state without erroring.

**Welcome.** Welcome detects `code.desktop` (as well as `com.visualstudio.code.desktop` if a user installed the Flatpak manually) and displays the source as `Microsoft` instead of `Flathub`.

## Claims and acceptance tests

Decision logic for archive installation and update lives in a small pure helper (version comparison, URL/SHA-256 validation, staging path confinement):

| Claim | Statement | How |
| --- | --- | --- |
| VS1 `verify_before_swap` | An update never replaces `~/.local/share/vscode` unless the downloaded archive's SHA-256 matches the digest returned by Microsoft's metadata JSON. | Property-tested & unit-tested with corrupted-archive negative control |
| VS2 `atomic_swap_preserves_state` | An interrupted download, extraction failure, or invalid archive leaves any existing `~/.local/share/vscode`, `~/.config/Code`, and `~/.vscode` untouched. | Tested with fault injection and symlink/swap failure cases |
| VS3 `no_flatpak_shim_for_native` | When the active `code` binary is not the Flatpak, Groves emits no Flatpak override and writes no `docker` shim; only extension installation is planned. | Unit-tested in `groves-engine::vscode` |
| VS4 `no_redistribution` | Neither Microsoft's VS Code binaries nor its repositories or extensions appear in the OS image or its SBOM. | Image check (`image/check-apps.sh` and `docs/redistribution.md` audit) |

Acceptance tests on an installed Alder image:

1. Fresh install, online: native VS Code lands in `~/.local/share/vscode`, appears once in the launcher with Alder's icon/theme, and Welcome marks VS Code ready from `Microsoft`.
2. Open VS Code and verify secret storage uses `gnome-keyring` (not basic plaintext fallback) and `code --install-extension ms-vscode-remote.remote-containers` passes Marketplace signature verification on Fedora 45 (verifying `openssl3-libs`).
3. Create an Ubuntu grove and a Fedora 45 grove; click **Open in VS Code** on each: VS Code attaches via native `/usr/bin/docker` (`podman-docker`) without any Flatpak shim; integrated terminal runs inside the grove; compiling a test binary works.
4. Simulate an update (older commit installed → newer metadata served): `~/.local/share/vscode` updates atomically, user settings and extensions survive, and a corrupted tarball leaves the prior install intact.
5. Inspect the image: `com.visualstudio.code` is absent from `alder.preinstall`, `openssl3-libs` and Electron runtime libraries are present, and zero Microsoft files exist under `/usr`.

## Design and boundaries

### Image changes (`image/Containerfile` and `image/rootfs/`)

- **Add explicit runtime libraries to `Containerfile`:**
  - `openssl3-libs` — required on Fedora 45 (which moved to OpenSSL 4) so VS Code's `@vscode/vsce-sign` can verify Marketplace extension signatures.
  - Verify and list Electron/Chromium runtime shared libraries explicitly so stripping `dnf` or changing unrelated packages cannot drop them: `nss`, `nspr`, `libsecret`, `krb5-libs`, `libxkbfile`, `libXScrnSaver`, `at-spi2-core`, `libdrm`, `mesa-libgbm`, `alsa-lib`.
- **Remove Flatpak preinstall:** delete `[Flatpak Preinstall com.visualstudio.code]` from `image/rootfs/usr/share/flatpak/preinstall.d/alder.preinstall` and update `image/check-apps.sh` and `image/vm/drill.sh` (expected preinstalled Flatpak count drops by 1).
- **Replace `/usr/bin/code`:** update `image/rootfs/usr/bin/code` to set `XDG_CURRENT_DESKTOP=Alder:GNOME` (preserving Wayland flags if needed) and exec `${XDG_DATA_HOME:-$HOME/.local/share}/vscode/bin/code "$@"` (falling back cleanly to `flatpak run com.visualstudio.code` only if the native install is absent and the user manually installed the Flatpak).
- **Update MIME defaults:** point `x-scheme-handler/vscode` in `image/rootfs/usr/share/applications/mimeapps.list` to `code-url-handler.desktop`.
- **User units under `/usr/lib/systemd/user/`:** ship `alder-vscode-install.service` (or combined `alder-vscode-update.service` + `alder-vscode-update.timer`) calling `/usr/libexec/alder-vscode-sync`.

### User-space installer & updater (`/usr/libexec/alder-vscode-sync`)

- Small Rust binary (or helper subcommand in an existing edge crate, using `rustls`—no `curl` shell parsing needed) running as the logged-in user.
- Fetches `https://update.code.visualstudio.com/api/update/linux-x64/stable/latest` (or `linux-arm64`), parses `url`, `sha256hash`, and `version`/`productVersion`.
- Compares against `~/.local/share/vscode/.alder-commit`; exits 0 immediately when current.
- Respects `alder-download-rules` (offline, metered, low battery).
- Downloads tarball to `~/.local/share/.vscode-stage-<pid>`, verifies SHA-256, extracts cleanly, swaps into `~/.local/share/vscode` using `renameat2(RENAME_EXCHANGE)` (falling back to two-step rename on first install), removes the old tree, and writes desktop files under `~/.local/share/applications/` and symlink `~/.local/bin/code`.
- Sets `Exec=env XDG_CURRENT_DESKTOP=Alder:GNOME /usr/bin/code ...` (or `--password-store=gnome-libsecret`) in `code.desktop` and `code-url-handler.desktop` so launches from the launcher and URL handler always unlock `gnome-keyring`.

### Groves & Welcome updates

- `crates/adapters/groves-engine/src/vscode.rs`: refine `Setup::detect` to check whether the active `code` launcher resolves to a Flatpak rather than assuming Flatpak whenever `flatpak info com.visualstudio.code` succeeds (handles dual-install cleanly).
- `apps/groves/app/groves-ui/src/dialogs.rs`: tailor the first-time Dev Containers consent copy based on `need.shim`—when `need.shim == false`, state only that the Dev Containers extension will be installed.
- `apps/welcome/model/src/lib.rs`, `apps/welcome/app/src/machine.rs`, `apps/welcome/model/src/view.rs`: accept `code` (and `com.visualstudio.code`) as ready desktop IDs, show source `"Microsoft"`, and observe the user install service if triggered from Welcome.

## Compatibility and reversibility

- **Existing installs with Flatpak VS Code:** A user upgrading from ISO 1/2 who already has `com.visualstudio.code` keeps working until they switch; `/usr/bin/code` prefers the native install when present and can fall back to the Flatpak if native is absent. Existing `~/.var/app/com.visualstudio.code/config/Code` settings are not silently deleted; migration (if wanted) is an explicit copy to `~/.config/Code`.
- **OS rollback (`bootc rollback`):** `~/.local/share/vscode`, `~/.config/Code`, and `~/.vscode` live in `/home` and are untouched by OS rollbacks.
- **Reversibility:** Low cost. Reverting to Flatpak is restoring one entry in `alder.preinstall`, reverting `/usr/bin/code` and `mimeapps.list`, and disabling the user timer.

## Alternatives

| Option | Verdict |
| --- | --- |
| **Keep Flathub `com.visualstudio.code` + `flatpak-spawn` shim** | Rejected. Fragile sandbox boundary for an IDE, requires mutating Flatpak overrides and maintaining a fake `docker` shim even though the host already has `podman-docker`. |
| **Bake Microsoft's RPM into `image/Containerfile`** | Rejected. Violates Microsoft's VS Code license (§5) and Alder's standing redistribution rule. |
| **Install VS Code inside every grove** | Kept only as a user-chosen option, not the default. Duplicates hundreds of MB, settings, and updates per grove. |
| **VSCodium as the default** | Rejected as default. Cannot run Microsoft's Dev Containers extension legally or technically. Still installable via Bazaar. |
| **Microsoft tarball in `~/.local/share/vscode` with Alder user updater (this RFC)** | **Proposed.** Native, official vendor binary, direct `/usr/bin/docker` via `podman-docker`, zero redistribution violation, simple self-contained updater. |

## Evidence and rollout

Checked (read in tree on 2026-12-27):
- `docs/rfcs/2026-12-10-vscode.md`, `docs/redistribution.md`, `image/Containerfile` (`podman-docker`, `podman.socket`), `image/rootfs/usr/bin/code`, `image/rootfs/usr/share/flatpak/preinstall.d/alder.preinstall`, `image/rootfs/usr/share/applications/mimeapps.list`, `image/rootfs/usr/libexec/alder-session`, `image/check-apps.sh`, `image/vm/drill.sh`.
- `crates/adapters/groves-engine/src/vscode.rs`, `apps/groves/app/groves-ui/src/dialogs.rs`, `apps/welcome/{model,app}/src/`.
- Not yet run on Fedora 45: live tarball launch, `@vscode/vsce-sign` with `openssl3-libs`, and full list of Electron dynamic library dependencies on the stripped release image.

Rollout steps:
1. Verify Electron shared-library dependencies (`ldd`) and `@vscode/vsce-sign` with `openssl3-libs` against the current Fedora 45 release image in a VM.
2. Add `openssl3-libs` and verified Electron libs to `image/Containerfile`.
3. Implement `alder-vscode-sync` with claims VS1–VS2 and its systemd user service/timer.
4. Cut over `/usr/bin/code`, `mimeapps.list`, `alder.preinstall`, `image/check-apps.sh`, `apps/welcome`, and `groves-engine`/`groves-ui` dialog copy.
5. Run the acceptance tests (Ubuntu + Fedora 45 groves, keyring check, update/corruption check) in a VM and on the owner's machine.

## Unresolved questions

1. **Owner:** Should native VS Code install automatically in the background after first boot (matching how `alder-flatpak-preinstall` behaves today), or only after the user clicks Install / accepts in Welcome (closing the consent question flagged in `docs/redistribution.md` row 18)?
2. **Owner:** When an update arrives while VS Code is running, should `alder-vscode-sync` defer the directory swap until the next timer tick when no `code` process is running (safest against Electron loading stale ASAR/helper files mid-session), or swap immediately? Proposed: defer swap if VS Code is running, and retry on next login/timer.
3. Should the native desktop file pass `--ozone-platform-hint=auto` (or `wayland`) by default so VS Code runs native Wayland cleanly on KWin?

## Decision log

2026-12-27: Owner directed moving away from Flatpak VS Code + the `flatpak-spawn` Podman shim to native VS Code. Drafted for owner review and acceptance.
