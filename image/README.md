# Image recipe

[`Containerfile`](Containerfile) is the whole operating system definition: Fedora's `bootc` base image; the session services of KDE Plasma as an explicit package list (KWin, PowerDevil, KScreen, the lock screen, System Settings and its login manager, no KDE apps); GTK 4, libadwaita and GNOME's everyday apps (the host-side ones as packages, the rest as preinstalled Flatpaks, [below](#gnomes-everyday-apps)); Flatpak with Flathub; Podman; and Alder's identity in [`rootfs/`](rootfs/).

Why the OS is built this way is in the [base image RFC](../docs/rfcs/2026-12-10-base-image-and-updates.md). Why KWin is in [the KWin platform RFC](../docs/rfcs/2026-12-10-kwin-platform.md). What goes in and what stays out is in the [default apps RFC](../docs/rfcs/2026-12-10-default-apps.md).

## Status

This is the Phase 0 recipe. What Phase 0 delivers from it is drawn in [`p0-1-plasma.png`](../design/mockups/p0-1-plasma.png): the Alder image, updating itself and rolling back. It has since gained Alder's own session and apps.

- **Built by CI.** Every change to the image builds it, checks it and runs the update drill ([`vm/drill.sh`](vm/drill.sh)); a successful drill on `main` publishes it ([below](#publishing)).
- **Installed, updated and rolled back in virtual machines.** The drill installs image A to a btrfs disk, boots it into Alder's session, lets the update timer refuse an unsigned B and stage a signed one, restarts into B and rolls back to A, with a file in `/var/home` surviving both transitions; it also boots an image whose desk never starts and picks the previous system in the boot menu ([below](#getting-back-the-previous-system)). Not yet tried: an interrupted download (#75).
- **A public pre-alpha installer ISO exists** ([download](https://alderlinux.dev/download/)).
- **Nothing has run on real hardware.**

The published image of 22 December 2026 (commit `220df3c7`):

| | |
| --- | --- |
| Packages | 1,542 |
| Size | 4.0 GB to download, in 92 layers; 8.3 GB unpacked |
| KWin, GTK, libadwaita | 6.8.4, 4.24.2, 1.10.0 |
| Kernel, bootc, Plasma Login Manager | 7.3.9, 1.17.1, 6.8.4 |

## What was learned on 10 December 2026

| Finding | How it is known |
| --- | --- |
| **Fedora 45's KDE login manager is Plasma Login Manager**, unit `plasmalogin.service`, version 6.8.4. SDDM is not installed by the KDE desktop group. Anything written for SDDM (themes, configuration paths) may not apply | The build log of the development image, and the login manager starting in the VM |
| The explicit session package set in the `Containerfile` (KWin, Plasma's session services, System Settings, NetworkManager, BlueZ, PipeWire, the GNOME everyday apps, fonts, Flatpak, Podman) comes to about **1,130 installed packages** in a trial on `fedora-bootc:45`; the visible launchers are Files, Text Editor, Image Viewer, Document Viewer, Calculator, System Monitor, Console and System Settings. `@kde-desktop` was 1,074 packages for the group alone plus a dozen KDE apps; its apps are gone, the session is unchanged. KWin and Plasma are 6.8.4 | A trial `dnf install` and the resulting `.desktop` files |
| `bootc container lint` on that image: **10 checks passed, 1 skipped, 4 warnings** (below) | The build log |
| **A disk is made with `bootc install to-disk --via-loopback`**, run from the image itself as a privileged container, writing to a raw file. With `--generic-image --filesystem xfs` it made a GPT disk (BIOS boot, a 512 MiB EFI partition, an XFS root); with `--filesystem btrfs` the same layout with a btrfs root (see below), deployed 71 layers (2.8 GB) in about a minute and installed GRUB through bootupd | The installer's log, which ends "Installation complete!" |
| That disk **boots in QEMU with KVM and UEFI firmware (OVMF)** to the boot menu entry "Alder Linux" and then to Plasma's first-boot setup screen | The serial log and a screenshot of the VM |
| `systemd-gpt-auto-generator` is **not** masked: on a disk installed that way it adds only an idle `boot.automount` over `/boot` (it points at the `boot.mount` ostree generated), the EFI partition is never mounted, the staged update is finalised and A -> B -> A passes, on btrfs and on XFS. The 10 December dropped update was real but not the EFI partition: `boot.automount` was not ordered against `ostree-finalize-staged.service`, so under load `/boot` was unmounted before the finalize ran ("Remounting /boot read-write: Invalid argument", #502). A drop-in orders the finalize after `boot.automount`; `image/check-finalize-order.sh` checks it | The drill's CI runs with the generator active and its log (`/boot` mounts, generated units) |
| An update that changes little is small: going from A to B, which differed in one marker file, fetched **4 changed layers, 2.8 kB**, out of 72 layers and 2.8 GB | The drill's log |

## What was checked before that

| Check | When | Result |
| --- | --- | --- |
| The names of the added packages exist in Fedora 45's repositories | 10 December 2026 | Found: `gtk4` 4.24.2, `libadwaita` 1.10.0, `gtk4-layer-shell` 1.3.0, `nautilus` 51.1, `gnome-text-editor` 51.0, `loupe`, `papers`, `adw-gtk3-theme` 6.5, `rsms-inter-fonts`, `jetbrains-mono-fonts`. Not packaged: Ghostty, Bazaar |
| What `plasma-workspace` contains | 10 December 2026 | `plasmashell`, `startplasma-wayland`, `ksmserver` and `plasma_session`. The shell's program is on disk whenever the services are; Alder's session will not start it |
| How Plasma's session starts | 10 December 2026 | systemd user units; the shell has its own (`plasma-plasmashell.service`) beside KWin's (`plasma-kwin_wayland.service`) |
| A narrower package set, chosen package by package without weak dependencies (KWin, the session services, GTK, GNOME's apps) | 10 December 2026 | Resolves on a plain Fedora 45 container: 684 packages, 556 MiB to download, about 2 GiB installed. Nothing was installed. It is the starting point for trimming the image in M1 |
| An earlier recipe on the same base, with a different desktop package group | 9 December 2026 | Built: 475 packages added (667 MiB download); `bootc container lint` passed 11 checks with 1 skipped and 3 warnings; `os-release` read `NAME="Alder Linux"`, `ID=alder`, `ID_LIKE=fedora`; bootc 1.17.1, kernel 7.3.8, Flatpak 1.18.6, Podman 6.2.1 |

Base image digest used on 9 December: `quay.io/fedora/fedora-bootc:45@sha256:ba4cc554293f3fb8846a0cbe469c85f434b2041d20ed49e9a2e38aec383491ae`. The digest used on 10 December was not recorded.

## Lint warnings left

`bootc container lint` on the published image of 22 December 2026: 11 checks passed, 1 skipped, 3 warnings.

1. **Content in `/run` and `/tmp`** left by `dnf` and by packages' install scripts. Clean up in the same `RUN` step.
2. **Non-empty log files** (`/var/log/dnf5.log`). Clean up in the same step.
3. **Content in `/var` without tmpfiles.d entries.** On a bootc system `/var` is machine state and is only populated from the image on first install. Two things matter here:
   - `flatpak remote-add` writes the Flathub remote into `/var/lib/flatpak`. That works for a fresh install but will not update on existing machines. Ship the remote as a file under `/usr/share/flatpak/remotes.d/` instead.
   - Package-created directories under `/var/cache` and `/var/lib` need `tmpfiles.d` entries; Fedora's Atomic desktop images carry these, and their configuration is the thing to copy.

## Other known gaps

- **Fedora branding** (#72). `fedora-release*` and `fedora-logos` are replaced by Fedora's `generic-release` and `generic-logos`, `plasma-lookandfeel-fedora` and Fedora's wallpaper are removed, and `os-release` is complete (`VERSION`, `IMAGE_ID`, `IMAGE_VERSION` = the build tag, `LOGO=alder-logo`, `SUPPORT_URL`). `image/check-branding.sh <image> [tag]` tests it (CI: the `drill` job). Left: GRUB's files are under `EFI/fedora` (the directory Fedora's signed shim expects). The login screen's wallpaper is Alder's (#1273): `usr/lib/plasmalogin/plasmalogin.conf.d/10-alder.conf` selects the image wallpaper plugin and the lock screen's rasterised `fen-dawn-lock.png`; seen in the dev VM, with the file bind-mounted over that directory ([before](../docs/evidence/first-boot/iso2/greeter-1273-before.png), [after](../docs/evidence/first-boot/iso2/greeter-1273-after.png)). The login screen's avatar, clock and card are still Plasma's (#58). The boot splash was not looked at in a VM; the boot menu was ([below](#getting-back-the-previous-system)).
- **The filesystem.** The first drill ran on XFS. The development image and the drill now install on **btrfs**, and A → B → A passes there with a file in `/var/home` surviving both transitions (log: [`docs/evidence/phase0/drill-btrfs.log`](../docs/evidence/phase0/drill-btrfs.log), 10 December 2026, bootc 1.17.1). The disk layout is in the [base image RFC](../docs/rfcs/2026-12-10-base-image-and-updates.md#disk-layout-btrfs-with-home-in-its-own-subvolume).
- **Icons** (#1310). `Alder` is the default icon theme: its own glyphs and folders, then `Inherits=Adwaita,breeze,hicolor`. System Settings asks for `systemsettings`, which the theme draws with Alder's Settings tile. `image/check-icons.sh <image>` tests the index, the caches, the launchers' icons and every SVG Alder ships, and refuses a planted fault of each kind (CI: the `drill` job).
- **The default apps.** Alder Terminal is the desk's terminal (#377; `/usr/bin/alder-terminal`, first in `/etc/xdg/xdg-terminals.list`, so `xdg-terminal-exec` opens it; built in the `terminal` stage); Bazaar, Chrome and VS Code are Flatpaks that `alder-flatpak-preinstall.service` installs after first boot (issues 138, 144). `image/check-apps.sh <image>` checks the wiring and the drill checks that they arrive. Groves is built into the image too (below). Not yet: Bazaar's curated page and `host-etc` override.
- **The shell profile.** `rootfs/etc/profile.d/zz-alder-prompt.sh` gives interactive bash the mockups' prompt (`[user@alder dir]$` on the host, `[user@grove dir]$` in a grove), history settings, colour `ls` and `grep`, the title `<alder or grove>: <path>` and the OSC 7 and OSC 133 marks, and under VTE 0.78 or later VTE's terminal properties (`vte.shell.preexec`, `postexec=<status>`, `precmd`, which is how Alder Terminal learns a command's start, end and status; `vte.sh`'s own hooks are replaced, so nothing is sent twice); the user's `~/.bashrc` wins. Groves links it into each grove at enter time. `image/check-shell-profile.sh` tests it in a Fedora container (CI job `shell-profile`).
- **Updates.** `bootc-fetch-apply-updates.timer` is masked because it applies and reboots by itself. Until `alder-update` (#153, #154), [`alder-update-stage.timer`](rootfs/usr/lib/systemd/system/alder-update-stage.timer) runs `bootc upgrade` five minutes after boot and then every six hours (#1312): it downloads and stages, never restarts, and the update applies at the next restart, with the previous image kept as the rollback. It does not download without a connection, on a metered one, on battery under 40%, for an origin that does not enforce signatures, or when the newest image is the one that was rolled back from. A notification says when an update waits. **To switch it off:** `sudo systemctl disable --now alder-update-stage.timer`. `image/check-update-stage.sh <image>` tests the reasons; the drill runs the timer, with a signed and an unsigned B.
- **Who updates what.** The system image: `alder-update-stage.timer`, above. Flatpak apps and runtimes installed for the whole system: [`alder-flatpak-update.timer`](rootfs/usr/lib/systemd/system/alder-flatpak-update.timer) runs `flatpak update --system` 15 minutes after boot and then every six hours (#1361), skipping for the same three reasons about the connection and the battery (both source `rootfs/usr/libexec/alder-download-rules`). Nothing is shown; a running app is left running and has the update at its next start. Apps a person installs only for their own account (`--user`) are not covered. It goes when Bazaar is shown to update apps by itself (#140). **To switch it off:** `sudo systemctl disable --now alder-flatpak-update.timer`. Firmware: fwupd, which `fwupd-refresh.timer` keeps informed; installing it is the person's choice.
- **Size.** The published image is 4.0 GB to download ([Status](#status)). Nothing has been trimmed yet.
- **Secure Boot.** No project key signs the NVIDIA and Broadcom `wl` modules yet ([below](#secure-boot)). The installer ISO and its disk encryption are in [`docs/installer-anaconda.md`](../docs/installer-anaconda.md).

Each of these is an issue in the [Phase 0 milestone](https://github.com/alderlinux/alder/milestones).

## The release image and the development overlay

The recipe builds what Alder writes in stages of its own (`build`, `groves`, `editor`, `terminal`, `files`, `kmods`, `lockpaper`), assembles the OS in `base`, and ships `release` (`base` with the package manager removed as the last step, [#263](https://github.com/alderlinux/alder/issues/263)). `image/check-no-pkgmgr.sh <image>` tests the last one. `image/check-services.sh <image>` asserts that sshd is not enabled and lists the enabled sockets (#1248); the preset `00-alder.preset` keeps Fedora's `90-default.preset` from turning it back on.

**The first sign-in is Alder's** (#1111). The greeter preselects the remembered session, else the first of its list, which puts files named `plasma*` first and sorts the rest by name. So the Plasma session, kept as a fallback, is shipped as `kde-plasma.desktop` with no translated names; `image/check-session-default.sh <image>` tests the rule. `PreselectedSession` stays unset: it would override every remembered choice.

**Groves** is built into the image by the `groves` stage: it builds `apps/groves` and the `groves-*` crates from this tree with `cargo --locked` (the workspace's folders are copied whole, since Cargo loads every member), and installs under `/usr` (binary, desktop file, icon, metainfo, D-Bus service). It is not on Flathub (owner decision, 11 December 2026), runs unsandboxed and updates with the OS. `podman.socket` is enabled for every user (`systemctl --global`), and `user@.service` delegates `cpu` and `cpuset` (with `io`, `memory`, `pids`) to user sessions for Groves' stats and limits. `image/check-groves.sh <image>` tests it.

[`dev/`](dev/) is the **development overlay**, and it is kept apart on purpose: a user `alder` with password `alder`, an SSH server that accepts one developer key (generated into `image/output/vm/` by `vm/build.sh`; only the public half is baked in), autologin into the Alder session, Plasma's first-boot wizard switched off, the insecure local registry `10.0.2.2:5000` (QEMU's name for the host), and `gnome-calculator`. It is built on the `base` stage, so it keeps `dnf`. A release image cannot pick it up: the release `Containerfile` never names it, `.containerignore` keeps it out of the build context, and `image/check-release.sh` (CI job `release-image-clean`) fails if either stops being true or if dev material appears in `rootfs/`. `image/check-access.sh <image>` reads the built image for the access defaults (accounts, keys, enabled remote-access and sharing units, sudo, polkit, autologin, SELinux; its `--selftest` runs in the same CI job, and the drill runs it on the built release image, not in the VM, which boots this overlay); the review and its boot evidence are in [`docs/evidence/first-boot/access-defaults.md`](../docs/evidence/first-boot/access-defaults.md) (#1118).

[`vm/`](vm/) runs it: `build.sh <tag>` builds the release and dev images, `drill.sh` is the A to B to A drill, `vmctl.sh`, `app.sh`, `click.sh`, `login.sh` and `deploy-bin.sh` drive a running VM, and `dev-build.sh` runs cargo in the Fedora container the image is built in. `refresh.sh` brings the dev VM to the image built from an up-to-date main checkout (build, registry, `bootc switch`, restart, check), so every lane tests what main ships: run `image/vm/refresh.sh` after `git pull` on `main`, and it stops nothing it did not start (stop the `alder-dev-registry` container afterwards). The VM's disk, keys and logs are in `image/output/vm/`, which git ignores. **One VM per lane, at most three at once:** each `ALDER_OUT` (default `image/output/vm`) that starts a VM claims a slot (0 to 2) in `/tmp/alder-vm-slots-<uid>`, which fixes the VM's name (`alder-dev-<slot>`) and SSH port (2222 + 10 x slot); `vmctl.sh slots` lists them, and a fourth VM is refused with the holders named. A lane works from its own `ALDER_OUT` (`vmctl.sh init-from <ALDER_OUT>` copies an installed disk, firmware variables and key into a new one), always passes the same `ALDER_OUT` to every script, and stops only its own VM (`vmctl.sh stop`), never another lane's. `deploy-bin.sh` uses `bootc usr-overlay`, which is a development convenience and unsupported on a real machine.

## Build and try

```sh
podman build -t alder:dev -f image/Containerfile .
podman run --rm alder:dev bootc container lint
```

To boot it, `image/vm/build.sh <tag>` builds the development image and [`vm/drill.sh`](vm/drill.sh) installs and drives it. By hand, the installer is run from the image itself; `output/` is ignored by git.

```sh
mkdir -p image/output
podman save --format oci-dir -o image/output/alder-oci alder:dev
truncate -s 30G image/output/alder.raw

# Run the installer from the image itself. It needs the image in the root container store
# (or the same image loaded into Docker), /dev, and a privileged container.
sudo podman run --rm --privileged --pid=host --security-opt label=disable \
  -v /dev:/dev -v /var/lib/containers:/var/lib/containers -v ./image/output:/output \
  alder:dev bootc install to-disk --via-loopback --generic-image --filesystem btrfs --karg=rootflags=compress=zstd:1 \
    --source-imgref oci:/output/alder-oci \
    --target-imgref registry.example.com/alder:dev \
    /output/alder.raw

# Boot it. The firmware paths are Debian's and Ubuntu's; Fedora keeps them under /usr/share/edk2/ovmf.
cp /usr/share/OVMF/OVMF_VARS_4M.fd image/output/vars.fd
qemu-system-x86_64 -enable-kvm -machine q35 -cpu host -smp 4 -m 8G \
  -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
  -drive if=pflash,format=raw,file=image/output/vars.fd \
  -drive file=image/output/alder.raw,format=raw,if=virtio \
  -device virtio-vga -nic user,model=virtio-net-pci
```

`--target-imgref` is where the installed system will look for updates. `registry.example.com/alder:dev` is a placeholder: name a registry of your own. The installer does not try to fetch it unless `--run-fetch-check` is given (bootc 1.17.1).

Nothing is pushed to `ghcr.io/alderlinux/alder` by hand. Only CI moves `:testing`, and it signs with the workflow's identity and the release key ([Publishing](#publishing), [releases RFC](../docs/rfcs/2026-12-10-releases-and-signing.md)).

## Getting back the previous system

When an update breaks the desk, the previous system is still on the disk and needs no desk or terminal to start.

1. Restart, or switch the machine off and on. When the boot menu appears, **press the down arrow**: that stops the countdown (five seconds) and the menu waits.
2. Choose the **second line** and press Enter. The first line is the system that starts by itself; the second is the one before it. Each line carries its build's day and name, as in `Alder Linux 26.12, 2026-12-22 sha-220df3c (development) (ostree:1)`.
3. The choice lasts for one start. **To stay there**, open a terminal and run `sudo bootc rollback` once (running it a second time undoes it). The next restart then starts this system by itself. The update timer does not bring the broken image back; it stages the next one that is published.

With a desk that still works, `sudo bootc rollback` and a restart do the same without the menu.

A machine installed from an image built before this note (22 December 2026, including the first pre-alpha ISO) keeps a menu that shows for **one second**: tap the down arrow repeatedly from the moment it restarts. Its lines may name older images or look alike until it takes its first update; go by their position.

Seen in a VM on 22 December 2026, with a newer image whose KWin was replaced by `false`, so that neither the login screen nor the session started: the previous line booted to the session with home intact, a plain restart after that went back to the broken image, and after `bootc rollback` it stayed. [`vm/drill.sh`](vm/drill.sh) step 6 repeats it. Not tried on real hardware or with an encrypted disk. Nothing falls back by itself (boot health is a draft, #1369).

Why the names need help: ostree rewrites the menu only when the kernel, initramfs or kernel arguments change, so each build carries a kernel argument of its own (`alder.build`, in `/usr/lib/bootc/kargs.d/`).

## The machine report

After installing, sign in and run this once, in a terminal, without `sudo`:

```sh
alder-machine-report
```

It takes about half a minute, writes `~/alder-machine-report.txt` and prints the path. It changes nothing and sends nothing. The file says what works, what does not and what it could not tell, and ends with the things only a person can check ([#164](https://github.com/alderlinux/alder/issues/164)). **To attach it**, drag the file into a comment on a GitHub issue. It leaves out serial numbers, addresses, machine, account and network names, disk identifiers and home paths, but its journal section is other programs' own words: read it first.

Tried in the VM, which has no GPU, radios or battery ([`check-machine-report.sh`](check-machine-report.sh), run by the drill). Not yet run on real hardware.

## Reinstalling

**Back up first.** Choosing **Use entire disk** again erases home. To keep it: **Unlock** the disk, choose **Mount point assignment**, map `/` to `root`, `/boot/efi` and `/boot` to the existing partitions (reformat `/boot`), add `/home` mapped to `home` with **Reformat off**, and create the account with the same user name. Before installing, the review must show `/home` as **mount**, not format. There is no one-click "Reinstall" choice, and everything outside home is replaced. Tried once, in a VM ([receipt](../docs/evidence/first-boot/reinstall.md)); not on real hardware.

## Publishing

[`publish.yml`](../.github/workflows/publish.yml) pushes the image to `ghcr.io/alderlinux/alder` (issue #67). The update drill builds the release image once, boots it and uploads it; when the drill succeeds on a push to `main`, `publish.yml` pushes it:

- `:sha-<commit>` is pushed first and never moves. Its digest is checked against `skopeo inspect` and written to the job summary.
- The digest is signed, and gets an SBOM and a provenance attestation, before `:testing` can move ([below](#verifying-an-image)).
- `:testing` is set last, and only if the commit it currently carries is an ancestor of this one, so a slower, older run cannot move it back.
- Drills of consecutive merges to `main` cancel each other, so a busy day can publish nothing: run the drill by hand on `main` (`gh workflow run "update drill" --ref main`, Actions tab) and its image is published the same way.
- A failed or cancelled drill, a pull request, or a fork never reaches the registry: the workflow starts only from a successful drill on `main`, always runs main's copy of the file, and has no credential but its own `GITHUB_TOKEN` (`packages: write`). A commit that changes nothing the drill watches (documentation only) produces no image.

**The package is public:** `podman pull ghcr.io/alderlinux/alder:testing` needs no login.

### Verifying an image

Images are signed with cosign's keyless mode (issue #68): the signature's certificate is issued to the publish workflow's GitHub OIDC identity and is recorded in the public Rekor log. There is no key. A verifier pins both of these, exactly:

| | |
|---|---|
| Certificate identity | `https://github.com/alderlinux/alder/.github/workflows/publish.yml@refs/heads/main` |
| OIDC issuer | `https://token.actions.githubusercontent.com` |

```sh
cosign verify \
  --certificate-identity https://github.com/alderlinux/alder/.github/workflows/publish.yml@refs/heads/main \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  ghcr.io/alderlinux/alder@sha256:<digest>
```

Verify the digest, not a tag. The SBOM (SPDX, from `syft`: the Fedora packages in the image) and the SLSA build provenance are attestations made by the same workflow with GitHub's attest actions, and are checked with the same identity:

```sh
gh attestation verify oci://ghcr.io/alderlinux/alder@sha256:<digest> --repo alderlinux/alder \
  --signer-workflow alderlinux/alder/.github/workflows/publish.yml \
  --predicate-type https://slsa.dev/provenance/v1      # or https://spdx.dev/Document/v2.3 for the SBOM
```

The installer ISO (`iso.yml`, issue #1251) is signed by a different workflow identity, and carries its own SBOM: the packages of the installer runtime image the ISO is built from (the payload image keeps the SBOM above). Download the ISO and check it against GitHub's attestation store:

```sh
gh attestation verify alder-testing-<commit>-x86_64.iso --repo alderlinux/alder \
  --signer-workflow alderlinux/alder/.github/workflows/iso.yml \
  --predicate-type https://spdx.dev/Document/v2.3
```

The same SBOM is in the run's `alder-iso-verification` artifact as `runtime.spdx.json`; `SHA256SUMS` and `manifest.json` are signed with `cosign verify-blob` and the identity `https://github.com/alderlinux/alder/.github/workflows/iso.yml@refs/heads/main`.

An image pushed from a fork, another workflow or another branch carries a different identity and fails; `publish.yml` checks that itself on every push by verifying with a wrong identity and requiring it to fail. The job summary of each run records the result.

### What an installed machine checks

The image carries a container signature policy (issue #74), and `bootc`, `skopeo` and `podman` all read it: `/usr/share/containers/policy.json`, `/usr/share/containers/registries.d/alder.yaml` and the public key `/usr/share/alder/alder-release.pub` (Fedora 45: bootc 1.17.1, skopeo 1.25.1, podman 6.2.1, containers-common 0.70.0, containers/image 5.42.1).

- An image from `ghcr.io/alderlinux/alder` is accepted only with a cosign signature made by the **release key**, stored beside it in the registry as the `.sig` tag. An unsigned image, or one signed by another key, is refused before any layer is fetched.
- **Why a key and not the keyless identity above.** containers/image can pin a Fulcio certificate only by an *email address* (`fulcio.subjectEmail`, checked against the certificate's email SANs). A GitHub workflow's identity is a URI SAN, which the policy cannot express, and it also reads only cosign's old `.sig` layout, not the bundle format cosign 3 writes by default. So keyless verification (above) is for people; the machine checks the key. `publish.yml` signs every image both ways, and fails before `:testing` moves if it cannot sign with the key.
- Everything else is unchanged: the policy's default is `reject` (bootc refuses an enforcing origin whose default is `insecureAcceptAnything`), and every other registry and transport (`containers-storage:` and the installer's embedded store, `oci:`, `dir:`, `docker-archive:`, `docker-daemon:`, any other registry, the drill's local registry, Groves' images) is listed as accepted. The Red Hat registries keep Fedora's own rules. The policy is read only when something is pulled from the registry, so a machine with no network boots and signs in as before.
- **A refusal is loud and harmless.** `bootc upgrade` and `bootc switch` fail with `Source image rejected: A signature was required, but no signature exists` (or `... signature verification failed`) and stage nothing; the booted deployment and the previous one are untouched, so `bootc rollback` and a reboot work as before. Rolling back to an image from before this policy leaves the machine without it.
- `image/check-sigpolicy.sh <image>` (CI, in the drill job) checks the files and, with a throwaway key and a local registry, that the image's own `skopeo` accepts a signed image and refuses an unsigned one and one signed by another key. `publish.yml` checks the real digest against the shipped key on every publish.
- Not covered: the first deployment of an installed machine (the installer's origin; issue #1154), and a machine that already runs an image from before the policy exists (it picks the policy up with the first update, unchecked).

### The release key

An ECDSA P-256 cosign key pair. The public half is in the repository (`image/rootfs/usr/share/alder/alder-release.pub`); the private half and its password are the repository secrets `COSIGN_PRIVATE_KEY` and `COSIGN_PASSWORD`, used only by `publish.yml`. To make a pair: `COSIGN_PASSWORD=... cosign generate-key-pair`, then `gh secret set COSIGN_PRIVATE_KEY < cosign.key` and `gh secret set COSIGN_PASSWORD`. If the secret is missing `publish.yml` fails at its signing step and publishes nothing.

Rotation is two releases, never one: (1) add the new public key to the policy (`keyPaths` accepts several) and publish, still signing with the old key; once the machines have taken that image, (2) switch the secret to the new key, publish, and later drop the old key from the policy. Changing the key in one step strands every installed machine, which refuses the next image. A leaked private key is the same two steps with the old key distrusted at once, and a machine that has not taken step 1 has to be reinstalled or given the new key by hand (`/etc/containers/policy.json` overrides the shipped file).

## GNOME's everyday apps

Issue #281. Alder ships GNOME's everyday suite so a fresh install is complete, minus every app Alder will own: **Alder ships no stand-in** (owner decision, 12 December 2026), so Files (Nautilus), Text Editor, System Monitor and Mission Center are left out until Alder Files, Editor and Monitor ship (#298, #296, #288); Alder Terminal is in (#377); the image may simply lack them meanwhile. The split of the rest follows Bluefin's: an app is a **package** when it needs the host or must work before the first network connection, and a **preinstalled Flathub Flatpak** (`rootfs/usr/share/flatpak/preinstall.d/alder.preinstall`, installed once after first boot by `alder-flatpak-preinstall.service`, never reinstalled after a user removes it) otherwise, so it updates independently of the image.

The first install may have to wait: offline, on a metered connection or on battery under 40% (the rules of the updates, `libexec/alder-download-rules`), or after a download that broke off. `flatpak preinstall` exits 0 when it cannot reach Flathub, so `libexec/alder-flatpak-preinstall` judges by what is installed (or was installed and then removed) and fails until everything is; the unit tries again after a minute, then at most every five. Once complete it keeps a stamp of the lists in `/var/lib/alder` and does nothing until an image changes them. To install over a metered connection anyway: `sudo flatpak preinstall`.

| Need | App | Delivery | Why |
| --- | --- | --- | --- |
| Files, text, system monitor | Alder's own apps (Files ships, #410) | Files: image package; the rest not shipped yet | No stand-ins (#298, #296, #288). Nothing in the image depends on Nautilus (checked: it is not pulled in, and no package requires it) |
| Disks | Disks (`org.gnome.DiskUtility`) | image package | Talks to the host's udisks and needs real device access |
| Images | Image Viewer (Loupe) | image package | Already shipped (#139); works offline from the first boot |
| Documents | Document Viewer (Papers) | image package | Same |
| Calculator | Calculator | image package | Same |
| Calendar, contacts | Calendar, Contacts | Flatpak | Update independently; they reach the host's evolution-data-server |
| Everyday tools | Clocks, Weather, Maps, Characters, Fonts | Flatpak | Weather and Maps use the host's geoclue |
| Video, music | Video Player (Showtime), Music, Audio Player (Decibels) | Flatpak | Music uses the host's localsearch |
| Camera, scanning | Camera (Snapshot), Document Scanner (Simple Scan) | Flatpak | Camera goes through PipeWire and the camera portal |
| System | Disk Usage Analyzer (Baobab), Logs | Flatpak | Logs reads the journal through its Flatpak permission |
| Remote desktop | Connections | Flatpak | |
| Store | Bazaar | Flatpak | #138 |

Left out on purpose: GNOME Software (Bazaar is the store), Tweaks, Refine and Extensions (one place for settings, #283), Console and Ptyxis, Nautilus, Text Editor, System Monitor and Mission Center (Alder's own apps). `image/check-apps.sh` asserts that none of them is installed, listed for preinstall or has a launcher. KDE's own apps were already left out of the package list (#278); of what `plasma-desktop` still brings, the font viewer and installer join the emoji picker in the hidden list (Fonts and Characters cover them), and the checker fails if any KDE launcher is visible. The launcher's default pins no longer name Files.

Files (#410): Alder Files is built in the Containerfile's `files` stage and installed under `/usr` with its launcher, icon and both bus services (`dev.alderlinux.Files`, `org.freedesktop.FileManager1`). It is the default for `inode/directory` (`rootfs/usr/share/applications/mimeapps.list`) and the only provider of `FileManager1`; Nautilus stays out, and `check-apps.sh` asserts all of it.

Services these apps expect from GNOME Shell's session, and what the image does about each:

| Service | Used by | Provided by | Outside GNOME |
| --- | --- | --- | --- |
| gvfs (fuse, MTP, SMB, NFS, GOA, gphoto2, AFC) | Files, every chooser | gvfs packages, D-Bus activated | Works as is |
| evolution-data-server | Calendar, Contacts (their Flatpaks talk to the host's `org.gnome.evolution.dataserver.*`), later the clock's calendar (#177, #236) | package, user units activated on demand | Works; it asks for secrets through the Secret Service |
| GNOME Online Accounts | Calendar, Contacts, Files (cloud) | `gnome-online-accounts` and its `-gtk` launcher | Adding an account has no GNOME Settings page to start from; until Alder Settings (#283) offers it, accounts are added from Calendar's and Contacts' own dialogs or `gnome-online-accounts-gtk` |
| Secret Service | every app: Chrome, VS Code, GOA, EDS, Wi-Fi passwords | `gnome-keyring` | The one provider, [below](#the-secret-store) (#1357) |
| geoclue | Weather, Maps | `geoclue2` with its demo agent | GNOME Shell is the authorising agent; here `geoclue-demo-agent` autostarts (`NotShowIn=GNOME`, so it runs in Alder's session) and approves every request, so the location portal's own prompt is the only gate |
| localsearch (tinysparql) | Music, Files search | package, user units activated on demand | Works; indexes `~/Music` and the other XDG folders by default |

Image size: the old GNOME set (Files, Text Editor, System Monitor and the rest) installs 750 packages and 2.45 GiB under `/usr` including the base; this one installs 796 packages and 2.72 GiB, a delta of **+46 packages and +283 MiB installed** (measured with `dnf install` on `fedora-bootc:45`, Containerfile package lists only). The Flatpaks are not in the image: about 1 GB of GNOME runtime and apps is downloaded to `/var` after first boot.

Needs a real desktop: whether every app opens from the launcher with its icon, follows Alder's colours and light/dark, whether the file choosers of the Flatpak apps work with no Files app, the geoclue and location-portal flow, GOA sign-in, and Camera.

## The secret store

**`gnome-keyring` is the only service that answers `org.freedesktop.secrets`** (#1357; provisional, the owner reviews later). The sign-in password unlocks its `login` keyring (`gnome-keyring-pam`, the lines Plasma Login Manager's PAM file already has), and `alder-keyring.service` makes the unlocked daemon the session's. Programs that use KWallet's interface (plasma-nm's Wi-Fi passwords) reach the same keyring: `/etc/xdg/kwalletrc` keeps KWallet's own daemon off, and `kwallet-pam` is not installed. Flatpak apps see `XDG_CURRENT_DESKTOP=Alder:GNOME` (`/var/lib/flatpak/overrides/global`), because Chrome and VS Code otherwise keep passwords under a fixed key for a desktop they do not know.

**Why not KWallet** (what #1357 proposed first): tried in the dev VM on 22 December 2026, its Secret Service (`ksecretd`, KWallet 6.33) writes a secret's value to disk about five seconds after the call returns, so one saved just before a shutdown came back empty, with its name intact; and it does not follow a password change. `gnome-keyring` wrote at once and `passwd` re-keys it.

**Changing the sign-in password.** With `passwd`, the keyring follows. Changed any other way (System Settings goes through AccountsService, which does not tell the keyring), the first use after the next sign-in asks "Unlock Login Keyring": type the **old** password. Nothing is lost. With automatic sign-in there is no password to unlock with, so the keyring asks for it.

**A machine that ran an earlier image:** keyrings in `~/.local/share/keyrings` are read as before. A KWallet in `~/.local/share/kwalletd` is left on disk and no longer read.

## Out of the box

Owner direction, 12 December 2026: **remove every bit of friction.** Image size, patent-encumbered codecs and non-free firmware and drivers do not count against anything. The release image has no package manager, so whatever a person would otherwise install is part of the image. `image/check-media.sh <image>` (CI, in the drill job) asserts each row; `check-apps.sh` asserts the Flatpak side.

| Area | What is in the image | How it is proved |
| --- | --- | --- |
| ffmpeg | RPM Fusion's `ffmpeg` and `libavcodec-freeworld`. They replace Fedora's `libavcodec-free` family (the base ships no `ffmpeg-free`); `ffmpegthumbnailer` | `ffmpeg -codecs` shows libx264, libx265, libfdk_aac, aac, mp3, VP9, AV1 and the VA-API and NVENC encoders; Fedora's free libraries are not installed beside them |
| GStreamer | plugins base, good, good-extras, bad-free, bad-free-extras, bad-freeworld, ugly, libav and OpenH264 (Fedora's `fedora-cisco-openh264` repository, enabled in the base, and `mozilla-openh264`) | `gst-inspect-1.0` shows avdec_h264, avdec_h265, avdec_aac, x264enc, x265enc, openh264, mpeg2dec, mpg123 and lame |
| Hardware video | `mesa-va-drivers-freeworld` (AMD), `intel-media-driver` (iHD, Broadwell and later), `libva-intel-driver` (i965, older Intel), `libva-nvidia-driver`; `libva-utils`, `vdpauinfo` | the driver files are in the directories libva searches (`dri`, `dri-freeworld`, `dri-nonfree`). Decode on a real GPU is not testable in CI |
| Images | glycin loaders (HEIF and AVIF, JPEG XL, SVG, image-rs: WebP, TIFF and more) that Loupe and GTK 4 use, `libheif-freeworld` (HEVC, so iPhone HEIC opens), Qt's `kimageformats` and `qtimageformats`, `glycin-thumbnailer`, command-line tools for AVIF, HEIF, JXL and WebP | libheif lists the libde265 and dav1d decoders; the loader files and Qt plugins exist |
| Flatpak codecs | `org.freedesktop.Platform.codecs-extra` (the extension that replaced `ffmpeg-full` and `openh264` in the 25.08 runtimes), in `preinstall.d` as a runtime on branch `26.08-extra`, the one the media apps use. Flatpak does not fetch it with an app, so it is listed | `check-apps.sh` (the entry and its branch), `vm/drill.sh` (it arrives after first boot) |
| Disks | `ntfs-3g`, `ntfsprogs`, `exfatprogs`, `dosfstools`, `udftools`, `hfsplus-tools`, `mtools`; `cifs-utils`, `nfs-utils`, `fuse-sshfs` | the mkfs, fsck and mount helpers are on the path |
| Archives | `7zip` (`7z`), `unrar` (RPM Fusion nonfree), `bsdtar` (libarchive: tar, zip, 7z, rar, iso and more), `zip`, `unzip`, `unar`, `xz`, `zstd` | the commands exist; bsdtar reads a 7z it did not write. Files' Compress and Extract (#452, #453) use libarchive and these |
| Phones | `gvfs-mtp`, `libmtp`, `gvfs-afc`, `gvfs-gphoto2` (already there), `libimobiledevice`, `usbmuxd`, `ifuse` | the packages, tools and udev rules. Needs a phone to prove more |
| Printing | `cups`, `cups-filters` with the driverless stack (`cups-filters-driverless`), `cups-browsed` (enabled), `ipp-usb` (USB printers that speak IPP), `cups-pdf`, Gutenprint, HPLIP, Foomatic and its PPD database, `bluez-cups`, `avahi` (enabled) and `nss-mdns` (`.local`), `system-config-printer-udev` | the packages, backends and filters exist; `cups.socket`, `cups.path`, `cups-browsed` and Avahi are enabled; nsswitch has `mdns4_minimal` |
| Scanning | `sane-backends` with the vendor backends, `sane-airscan` (driverless network scanners), `libsane-hpaio` | the libraries exist and the backends are in `dll.conf` |
| Bluetooth | `bluez`, `bluez-obexd` (file transfer; the user service is D-Bus activated), `bluez-cups`; PipeWire's BlueZ plugin with SBC, AAC, aptX (`pipewire-codec-aptx`, `libfreeaptx`), LDAC (`libldac`), LC3 and Opus, and the mSBC and CVSD headset profiles; `pipewire-alsa`, `-jack`, `-v4l2`, libcamera | the codec plugins exist; HFP and HSP are WirePlumber's native backend, which stays on |
| Sharing | `samba`, `samba-client`, `samba-usershares`, `wsdd`; see the next section | `testparm`, the unit files, the on/off script on a fake directory, and a normal user running `net usershare add` |
| Fonts | Noto Sans CJK and Serif CJK, Noto Color Emoji, Noto Serif and Mono, Liberation (Arial, Times New Roman, Courier New), Carlito (Calibri), Caladea (Cambria), DejaVu, and what the image already had | `fc-match` for each Microsoft name, `fc-list` finds fonts for ja, zh, ko, ar, he, hi, th, ru and el |
| Firmware | every subpackage of `linux-firmware` (the base installs only the metapackage, which does not pull them): AMD, Intel Wi-Fi, Bluetooth, audio and GPU, Atheros, Realtek, MediaTek, Broadcom, Qualcomm, Marvell, NXP, TI, NVIDIA GSP and the rest; `alsa-sof-firmware`, `alsa-firmware` | the packages and the files under `/usr/lib/firmware` |
| Updates and power | `fwupd` with its refresh timer enabled; `power-profiles-daemon` (Fedora 45 also has `tuned-ppd`; the shell and System Settings talk to power-profiles-daemon, so there is one); `thermald`; `zram-generator-defaults`; `irqbalance`; `libinput-utils` | the packages, the timer, `powerprofilesctl`, the zram configuration |
| Network | VPN plugins (OpenVPN, OpenConnect, L2TP, PPTP, with their Plasma pages), WireGuard (built into NetworkManager), `ModemManager`, `NetworkManager-wwan`, `usb_modeswitch` and the provider database for mobile broadband | the packages and plugin files |
| Command line | bash completion, `man-db`, `rsync`, `nano`, `wl-clipboard` | the packages |

### Sharing a folder from Files

A folder is shared with Samba's **usershares**: a normal user runs `net usershare add <name> <path> <comment> <acl> guest_ok=y`, which writes one small file into `/var/lib/samba/usershares`. No root, no `smb.conf` edit, no restart. Files will do this behind a sheet ([issue](https://github.com/alderlinux/alder/issues?q=is%3Aissue+Share+this+folder)).

- `/etc/samba/smb.conf` serves nothing else: no `[homes]`, no printers, no NetBIOS (SMB 445 only, SMB2 or newer, guests as "Bad User").
- The directory is mode **1777** (`usr/lib/tmpfiles.d/alder-samba.conf`), so any user may create a share without being in the `usershares` group. The package creates that group and its own mode 1770; there is no step where the image could add a user it never creates to a group. Each share file belongs to its creator (`usershare owner only`).
- **Nothing listens until there is something to share.** `alder-sharing.path` watches the directory and runs `alder-sharing.service` (`/usr/libexec/alder-sharing-sync`), which starts `smb.service` and `wsdd.service` while any usershare exists and stops them when the last one goes. It runs once at boot too. `smb`, `nmb` and `wsdd` are not enabled.
- **The firewall opens for a share on trusted networks only.** `alder-sharing-sync` adds `samba` and `wsdd` to the `home` and `work` zones at run time while a usershare exists, and removes them with the last one. See [Firewall](#firewall).
- `wsdd` makes Windows 10 and 11 list the machine under Network; Macs and Linux see it through Avahi. Windows names the machine by its hostname.
- The ACL is given as a SID (`S-1-1-0:R` is Everyone), not as a name: resolving "Everyone" needs `smbd` running, and it is not running before the first share. Files must pass the SID.
- SELinux: sharing a folder in a home directory needs the `samba_export_all_rw` boolean; the sync script sets it at runtime, again on each boot. Not tested here (the build has no SELinux).
- Not done: a share that asks for a login. Guest shares only for now; read-write for guests needs the folder's permissions to allow the `nobody` user, which is a Files decision (in the issue).

### Firewall

`firewalld` is installed and enabled. Its default zone is `public`, so every new network is untrusted until a person says otherwise. Alder replaces three of firewalld's zones ([`rootfs/usr/lib/firewalld/zones/`](rootfs/usr/lib/firewalld/zones/)):

| Zone | Open | While a folder is shared |
| --- | --- | --- |
| `public` (default) | DHCPv6, SSH | nothing more |
| `home`, `work` | DHCPv6, SSH, mDNS | Samba, wsdd |

A network is marked trusted in System Settings (the connection, General, Firewall zone) or with `nmcli connection modify <name> connection.zone home`, then reconnecting. The SSH server is off by default; the rule only means that turning it on works.

What this costs on an unmarked network: network printers, scanners and `.local` names are not found, shared folders cannot be opened from other computers, and no other program can be reached from outside (game or file-transfer apps that wait for a connection). Unlike Fedora Workstation, no high ports are open. `firewall-cmd --reload` drops the sharing rules until the shared folders next change or the machine restarts.

The drill connects from a second network namespace to prove the public and home rows. It does not use a real LAN, a Windows client or the System Settings control.

### Not in the image, and why

| Item | Why |
| --- | --- |
| Microsoft core fonts (`msttcore-fonts-installer`) | Not packaged in Fedora or RPM Fusion; the installer RPM downloads the fonts from a third-party site (SourceForge) during installation, which makes the build depend on that site. Liberation, Carlito and Caladea are metric-compatible: documents keep their layout |
| VDPAU drivers (`mesa-vdpau-drivers-freeworld`) | Mesa dropped VDPAU in 25.3; Fedora 45 has no such package. VA-API covers the same hardware. NVIDIA's own VDPAU library comes with its driver |
| `gstreamer1-vaapi` | Gone in GStreamer 1.28; `gst-va` (in plugins-bad) replaces it and is installed |
| A second Flatpak codecs branch | A Flatpak ref is one group in a preinstall file and a second file for the same ref replaces the first (tried). The apps on GNOME 50 (Logs, Document Scanner) play no media |
| Touchpad gestures (`touchegg`) | Needed on X11 only. KWin on Wayland handles multi-finger swipes, pinch and tap itself (libinput); there is nothing to install. Defaults for tap-to-click and natural scrolling are a Settings matter |
| Input methods for CJK typing (`fcitx5`, `ibus`) | Not added: they need session environment wiring and a Settings page; filed with the Settings issues |
| `tuned` and `tuned-ppd` | One power daemon is enough, and the shell is written against power-profiles-daemon |

Needs real hardware, not testable in CI or a VM: VA-API decode and encode on each GPU vendor, a printer, a scanner, an iPhone and an Android phone, Bluetooth pairing, LDAC and aptX negotiation, a Windows machine finding the share, SELinux and the Samba boolean, firmware updates from LVFS.

## Drivers

Owner decision, 11 December 2026: there is **one image for everyone**. The NVIDIA driver and the proprietary Wi-Fi and Bluetooth drivers and firmware people need are in it; there is no `-nvidia` variant. On a machine without the hardware the modules do not load and nothing runs.

| What | How | Why |
| --- | --- | --- |
| NVIDIA kernel modules | NVIDIA's **open** modules (`nvidia`, `nvidia-drm`, `nvidia-modeset`, `nvidia-uvm`, `nvidia-peermem`), built from [negativo17's `nvidia-kmod` SRPM](https://negativo17.org/nvidia-driver/) (pinned, below) in the `kmods` stage of the `Containerfile`, against the image's exact kernel | Universal Blue prebuilds kmods in separate images (`ublue-os/akmods-*`) for *their* kernel; Alder uses Fedora's own `fedora-bootc` kernel, which would drift from theirs. Building in our own stage means the kernel and modules cannot disagree. A kmod RPM requires `kernel-uname-r` of one kernel, so a mismatch fails the build, and `check-kmods.sh` checks again on the finished image |
| NVIDIA userspace | negativo17 `nvidia-driver` (GL, EGL, EGL-wayland, GBM, Vulkan), `nvidia-driver-cuda` and `-cuda-libs` (`nvidia-smi`, `libcuda`, NVML, NVENC/NVDEC), `libva-nvidia-driver` | Same version as the modules (checked). KWin Wayland needs GBM, EGL-wayland and `nvidia-drm.modeset=1`, set in `modprobe.d/alder-gpu.conf` (an option, not a kernel argument: it only applies when the module loads) |
| Older NVIDIA cards | **Maxwell, Pascal and Volta (GTX 7xx to 10xx, Titan V) keep nouveau** (NVK for Vulkan). The open modules do not support them and NVIDIA's current branch no longer builds for them | The `nouveau` module is not blacklisted. It is replaced by `/usr/libexec/alder-gpu-guard`, which refuses to load nouveau only when an NVIDIA display device matches the `nvidia` module's aliases *and* the module can load (no lockdown, or its signer is in the kernel's keyring). So Turing and newer use `nvidia`; older cards, non-NVIDIA machines and Secure Boot machines that have not enrolled the key keep today's behaviour. The package's own `blacklist nouveau` file is deleted from the image |
| Containers | The GPU libraries are in the image. `nvidia-container-toolkit` is **not**: it is not in negativo17 or Fedora, only in NVIDIA's own repository | GPU in Groves is a follow-up: add NVIDIA's repository for one package and a CDI-generation unit |
| Broadcom Wi-Fi | `kmod-wl` built in the same stage from RPM Fusion's `wl-kmod`, plus `broadcom-wl`. ssb, bcma, b43, b43legacy and brcmsmac are blacklisted so `wl` wins. **`brcmfmac` is not**, though the stock package blacklists it: it drives newer chips that `wl` does not | |
| Wi-Fi and Bluetooth firmware | Fedora's `linux-firmware` subpackages: Intel (`iwlwifi-dvm/mvm/mld`, `iwlegacy`, `iwlbluetooth`), Atheros, Realtek, MediaTek, Broadcom (`brcmfmac`), Marvell/NXP, TI, Atmel, Libertas | The `fedora-bootc` base installs without weak dependencies and lacked the Intel Wi-Fi and Bluetooth ones |
| Media codecs | RPM Fusion: `mesa-va-drivers-freeworld` (H.264/HEVC VA-API on AMD), `intel-media-driver`, `libavcodec-freeworld` (full codecs for Qt/KDE and native apps) | What Bluefin ships by default. The rest of the media stack is in [Out of the box](#out-of-the-box) |

**Size** (local, uncompressed, release image): 4.35 GB before, 5.93 GB after, **+1.58 GB**. Of that about 1 GB is NVIDIA userspace and firmware (`nvidia-driver-libs` 383 MB, `-cuda-libs` 469 MB, `nvidia-kmod-common`'s GSP firmware 108 MB, `nvidia-driver-common` 133 MB, compressed sizes), about 100 MB is Intel Wi-Fi and Bluetooth firmware, 95 MB is the VA-API drivers. The CUDA libraries are the one piece that could go (they also hold NVDEC/NVENC, which `libva-nvidia-driver` needs). Updates still transfer only changed layers.

Not included: 32-bit libraries (Steam and Wine arrive as Flatpaks, which bring their own NVIDIA GL extension; **its version must match the driver**, which negativo17 may bump before Flathub follows), the closed-module NVIDIA branch, Optimus switching tools.

### negativo17's files are pinned

[`negativo17/packages.lock`](negativo17/packages.lock) names every file taken from negativo17 and its sha256. [`negativo17/fetch.sh`](negativo17/fetch.sh) takes each from the project's copy in `ghcr.io/alderlinux/alder` (written by the [`negativo17 copy`](../.github/workflows/negativo17-cache.yml) workflow, on `main` only), else from negativo17.org, and fails unless the sha256 and negativo17's signature match. So a build does not depend on negativo17 being up, and the driver no longer moves by itself: the [`negativo17 updates`](../.github/workflows/negativo17-updates.yml) workflow runs `image/negativo17/update.sh` once a day and proposes a new lock (a pull request, or an issue naming the branch if the repository does not let workflows open one). Merge it only after its drill passes. That is needed for every new driver, including a security fix, and for a new Fedora release. A new kernel needs no change: the modules are built from the pinned source RPM.

### Secure Boot

Out-of-tree modules load under Secure Boot only if signed by a key the machine trusts. Every module is signed in the `kmods` stage (`kmods/build.sh`):

- **With the project key**: the build secrets `alder_kmod_key` and `alder_kmod_cert` (`podman build --secret id=alder_kmod_key,src=KEY --secret id=alder_kmod_cert,src=CERT`; `vm/build.sh` takes `ALDER_KMOD_KEY_FILE` and `ALDER_KMOD_CERT_FILE`). The public certificate is shipped at `/usr/share/alder/secureboot/alder-kmod.der`. CI uses it only on pushes to main, from the repository secrets `ALDER_KMOD_KEY` and `ALDER_KMOD_CERT`, and then requires it (`check-kmods.sh --require-project-signature`).
- **Without them** (pull requests, local builds): a throwaway key made inside the build and discarded. Those modules load with Secure Boot off; with it on, the guard leaves nouveau running, so the machine still gets a desktop.

**Owner action:** run `image/kmods/make-signing-key.sh <empty dir>` once, add the two repository secrets it describes, keep an offline copy of the key. Nothing is committed and no key exists yet.

**User action, once per machine, with Secure Boot on:**

```sh
sudo mokutil --import /usr/share/alder/secureboot/alder-kmod.der   # choose a one-time password
systemctl reboot                                                    # at the blue MOK screen: Enroll MOK, enter the password
```

### Checks

`check-kmods.sh <image>` (CI, in the drill job): one kernel; nvidia and wl modules have that kernel's vermagic and `modinfo` works; modules are signed; kernel modules and userspace are one driver version; Turing and Ada are in the nvidia aliases and Pascal is not; firmware and codec packages are present; nothing blacklists nouveau or brcmfmac; the guard decides correctly on fake devices.

### Needs real hardware

Not testable in CI or a VM: KWin on an NVIDIA GPU (Wayland session, suspend and resume, hybrid laptops), nouveau on a Pascal card, `wl` on a BCM43xx chip, MOK enrolment on a Secure Boot machine, VA-API decode, and the guard's keyring test (`/proc/keys`) under real lockdown.

**The Home backup service** (#569, #574): `alder-backupd` is built with the other services (stage `build`) and installed in `/usr/libexec`. Its D-Bus file (`dev.alderlinux.Backup1`) starts `alder-backupd.service` on the first call; `alder-backupd-watch.service`, wanted by `alder-workspace.target`, starts it with the session only while `when_connected = true` is in `~/.config/alder/backup.toml` (an `ExecCondition`, so nothing is enabled by writing to `/etc` or `/var`). `image/check-backup.sh <image>` tests the files, the condition on five spellings of the file, the binary's libraries and that nothing lives under `/etc` or `/var` (CI, in the drill job). The Settings page is #572.
