# Image recipe

[`Containerfile`](Containerfile) is the whole operating system definition: Fedora's `bootc` base image; the session services of KDE Plasma as an explicit package list (KWin, PowerDevil, KScreen, the lock screen, System Settings and its login manager, no KDE apps); GTK 4, libadwaita and GNOME's everyday apps; Flatpak with Flathub; Podman; and Alder's identity in [`rootfs/`](rootfs/). It is about eighty lines.

Why the OS is built this way is in the [base image RFC](../docs/rfcs/2026-12-10-base-image-and-updates.md). Why KWin is in [the KWin platform RFC](../docs/rfcs/2026-12-10-kwin-platform.md). What goes in and what stays out is in the [default apps RFC](../docs/rfcs/2026-12-10-default-apps.md).

## Status

This is the Phase 0 recipe. What Phase 0 delivers from it is drawn in [`p0-1-plasma.png`](../design/mockups/p0-1-plasma.png): stock KDE Plasma, booted from the Alder image, updating itself and rolling back.

- **Built, installed to a disk and booted, on 10 December 2026, in a development form of this recipe:** the base, the KDE desktop group, Plasma Login Manager, Flatpak with Flathub, Podman and Alder's `os-release`. It reached Plasma's first-boot setup screen in a virtual machine.
- **Not built:** this file as it stands. It adds one step to what was built (GTK's layer-shell library, GNOME's everyday apps, the GTK 3 theme, Inter) and leaves out what the development form had for testing only (a fixed user and password, an SSH server and key, a local registry, Distrobox).
- **Updated and rolled back, on 10 December 2026, in that development form, in a virtual machine:** image A installed, upgraded to image B, restarted into B, rolled back with `bootc rollback`, restarted into A. The images were unsigned and came from a local registry. Not yet tried: a file surviving both transitions, an interrupted download, a tampered image. The drill's script is [`vm/drill.sh`](vm/drill.sh).
- **Not done at all:** CI, pushing, signing, Alder's own session.

## What was learned on 10 December 2026

| Finding | How it is known |
| --- | --- |
| **Fedora 45's KDE login manager is Plasma Login Manager**, unit `plasmalogin.service`, version 6.8.4. SDDM is not installed by the KDE desktop group. Anything written for SDDM (themes, configuration paths) may not apply | The build log of the development image, and the login manager starting in the VM |
| The explicit session package set in the `Containerfile` (KWin, Plasma's session services, System Settings, NetworkManager, BlueZ, PipeWire, the GNOME everyday apps, fonts, Flatpak, Podman) comes to about **1,130 installed packages** in a trial on `fedora-bootc:45`; the visible launchers are Files, Text Editor, Image Viewer, Document Viewer, Calculator, System Monitor, Console and System Settings. `@kde-desktop` was 1,074 packages for the group alone plus a dozen KDE apps; its apps are gone, the session is unchanged. KWin and Plasma are 6.8.4 | A trial `dnf install` and the resulting `.desktop` files |
| `bootc container lint` on that image: **10 checks passed, 1 skipped, 4 warnings** (below) | The build log |
| **A disk is made with `bootc install to-disk --via-loopback`**, run from the image itself as a privileged container, writing to a raw file. With `--generic-image --filesystem xfs` it made a GPT disk (BIOS boot, a 512 MiB EFI partition, an XFS root); with `--filesystem btrfs` the same layout with a btrfs root (see below), deployed 71 layers (2.8 GB) in about a minute and installed GRUB through bootupd | The installer's log, which ends "Installation complete!" |
| That disk **boots in QEMU with KVM and UEFI firmware (OVMF)** to the boot menu entry "Alder Linux" and then to Plasma's first-boot setup screen | The serial log and a screenshot of the VM |
| On a disk installed that way, `systemd-gpt-auto-generator` mounts the EFI partition over `/boot`; the unit that finalises a staged deployment at shutdown then fails ("Remounting /boot read-write: Invalid argument") and **the staged update is dropped silently** | **Confirmed by the update drill.** Without the mask the upgrade to B was staged and then lost at shutdown with that error, and the machine came back on A. With `systemd-gpt-auto-generator` masked, as this recipe does, the drill passed: B booted, and the rollback returned to A |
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

## Lint warnings to clear in Phase 0

Seen on the development build.

1. **Content in `/run` and `/tmp`** left by `dnf` and by packages' install scripts. Clean up in the same `RUN` step.
2. **An `/etc/passwd` entry with no `sysusers.d` entry.** It came from the user baked into the development image. This recipe creates no user, so it should not appear; if a later step adds a system user, it needs a `sysusers.d` file.
3. **Non-empty log files** (`/var/log/dnf5.log`). Clean up in the same step.
4. **Content in `/var` without tmpfiles.d entries.** On a bootc system `/var` is machine state and is only populated from the image on first install. Two things matter here:
   - `flatpak remote-add` writes the Flathub remote into `/var/lib/flatpak`. That works for a fresh install but will not update on existing machines. Ship the remote as a file under `/usr/share/flatpak/remotes.d/` instead.
   - Package-created directories under `/var/cache` and `/var/lib` need `tmpfiles.d` entries; Fedora's Atomic desktop images carry these, and their configuration is the thing to copy.

## Other known gaps

- **Fedora branding.** `os-release` is replaced, but Fedora logos, the `fedora-release` packages and the Fedora Flatpak remote service are still present, and GRUB's files are under `EFI/fedora`. A redistributed image must remove Fedora's marks to follow its trademark guidelines. Plasma's first-boot screen says "Welcome to Plasma Desktop"; KDE's names must not appear as Alder's either.
- **The `os-release` here is minimal.** A real one keeps the fields tools expect (`VERSION`, `IMAGE_ID`, `IMAGE_VERSION`, a support URL).
- **No Alder software and no Alder session yet.** The session this image offers is Plasma's. A session entry that starts KWin and the services without Plasma's shell is Phase 0's first gate, and it is added beside Plasma's, not in its place.
- **The `/boot` fix** masks a systemd generator for the whole system. It is confirmed; it still needs narrowing to the one mount it is about.
- **The filesystem.** The first drill ran on XFS. The development image and the drill now install on **btrfs**, and A → B → A passes there with a file in `/var/home` surviving both transitions (log: [`docs/evidence/phase0/drill-btrfs.log`](../docs/evidence/phase0/drill-btrfs.log), 10 December 2026, bootc 1.17.1). What `bootc install to-disk` makes, and what the installer still has to add, is in the [base image RFC](../docs/rfcs/2026-12-10-base-image-and-updates.md#disk-layout-btrfs-with-home-in-its-own-subvolume).
- **The default apps.** Ghostty is built into the image (stage `ghostty`); Bazaar, Chrome and VS Code are Flatpaks that `alder-flatpak-preinstall.service` installs after first boot (issues 138, 144). `image/check-apps.sh <image>` checks the wiring and the drill checks that they arrive. Not yet: Groves (not on Flathub), Bazaar's curated page and `host-etc` override, a seeded Ghostty configuration and theme.
- **Updates.** `bootc-fetch-apply-updates.timer` is masked because it applies and reboots by itself. `alder-update` replaces it: stage in the background, tell the user, restart when they choose.
- **Size.** About 4 GiB of packages on top of the base for the KDE group. Not measured for this recipe.
- **NVIDIA, Secure Boot keys, disk encryption defaults, installer ISO**: not addressed here. See the [architecture](../docs/architecture.md).

Each of these is an issue in the [Phase 0 milestone](https://github.com/alderlinux/alder/milestones).

## The release image and the development overlay

The recipe has three stages: `build` (Rust, against Fedora's GTK), `base` (the OS) and `release` (`base` with the package manager removed as the last step, [#263](https://github.com/alderlinux/alder/issues/263)). `image/check-no-pkgmgr.sh <image>` tests the last one.

[`dev/`](dev/) is the **development overlay**, and it is kept apart on purpose: a user `alder` with password `alder`, an SSH server that accepts one developer key (generated into `image/output/vm/` by `vm/build.sh`; only the public half is baked in), autologin into the Alder session, Plasma's first-boot wizard switched off, the insecure local registry `10.0.2.2:5000` (QEMU's name for the host), and `gnome-calculator`. It is built on the `base` stage, so it keeps `dnf`. A release image cannot pick it up: the release `Containerfile` never names it, `.containerignore` keeps it out of the build context, and `image/check-release.sh` (CI job `release-image-clean`) fails if either stops being true or if dev material appears in `rootfs/`.

[`vm/`](vm/) runs it: `build.sh <tag>` builds the release and dev images, `drill.sh` is the A to B to A drill, `vmctl.sh`, `app.sh`, `click.sh`, `login.sh` and `deploy-bin.sh` drive a running VM, and `dev-build.sh` runs cargo in the Fedora container the image is built in. The VM's disk, keys and logs are in `image/output/vm/`, which git ignores. `deploy-bin.sh` uses `bootc usr-overlay`, which is a development convenience and unsupported on a real machine.

## Build and try

```sh
podman build -t alder:dev -f image/Containerfile .
podman run --rm alder:dev bootc container lint
```

Neither command has been run on this file as it stands. The steps below are the ones that worked for the development image, with its names replaced; `output/` is ignored by git.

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
    --target-imgref ghcr.io/alderlinux/alder:testing --skip-fetch-check \
    /output/alder.raw

# Boot it. The firmware paths are Debian's and Ubuntu's; Fedora keeps them under /usr/share/edk2/ovmf.
cp /usr/share/OVMF/OVMF_VARS_4M.fd image/output/vars.fd
qemu-system-x86_64 -enable-kvm -machine q35 -cpu host -smp 4 -m 8G \
  -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
  -drive if=pflash,format=raw,file=image/output/vars.fd \
  -drive file=image/output/alder.raw,format=raw,if=virtio \
  -device virtio-vga -nic user,model=virtio-net-pci
```

`--target-imgref` is where the installed system will look for updates. `--skip-fetch-check` is needed while nothing has been pushed there.

Not run yet, by anyone: pushing and signing, and the update and rollback inside the VM.

```sh
podman push alder:dev ghcr.io/alderlinux/alder:testing
cosign sign ghcr.io/alderlinux/alder@<digest>

# inside the VM
bootc status
bootc upgrade        # stage B
systemctl reboot
bootc rollback       # back to A
```
