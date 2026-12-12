# Image recipe

[`Containerfile`](Containerfile) is the whole operating system definition: Fedora's `bootc` base image; the session services of KDE Plasma as an explicit package list (KWin, PowerDevil, KScreen, the lock screen, System Settings and its login manager, no KDE apps); GTK 4, libadwaita and GNOME's everyday apps (the host-side ones as packages, the rest as preinstalled Flatpaks, [below](#gnomes-everyday-apps)); Flatpak with Flathub; Podman; and Alder's identity in [`rootfs/`](rootfs/). It is about eighty lines.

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
| `systemd-gpt-auto-generator` is **not** masked: on a disk installed that way it adds only an idle `boot.automount` over `/boot` (it points at the `boot.mount` ostree generated), the EFI partition is never mounted, the staged update is finalised and A -> B -> A passes, on btrfs and on XFS. A 10 December reading that it mounted the EFI partition over `/boot` and dropped the update was not reproduced | The drill's CI runs with the generator active and its log (`/boot` mounts, generated units) |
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
- **The default apps.** The image ships no terminal until Alder Terminal does (issue 297); Bazaar, Chrome and VS Code are Flatpaks that `alder-flatpak-preinstall.service` installs after first boot (issues 138, 144). `image/check-apps.sh <image>` checks the wiring and the drill checks that they arrive. Groves is built into the image too (below). Not yet: Bazaar's curated page and `host-etc` override.
- **The shell profile.** `rootfs/etc/profile.d/zz-alder-prompt.sh` gives interactive bash the mockups' prompt (`[user@alder dir]$` on the host, `[user@grove dir]$` in a grove), history settings, colour `ls` and `grep`, the title `<alder or grove>: <path>` and the OSC 7 and OSC 133 marks; the user's `~/.bashrc` wins. Groves links it into each grove at enter time. `image/check-shell-profile.sh` tests it in a Fedora container (CI job `shell-profile`).
- **Updates.** `bootc-fetch-apply-updates.timer` is masked because it applies and reboots by itself. `alder-update` replaces it: stage in the background, tell the user, restart when they choose.
- **Size.** About 4 GiB of packages on top of the base for the KDE group. Not measured for this recipe.
- **NVIDIA, Secure Boot keys, disk encryption defaults, installer ISO**: not addressed here. See the [architecture](../docs/architecture.md).

Each of these is an issue in the [Phase 0 milestone](https://github.com/alderlinux/alder/milestones).

## The release image and the development overlay

The recipe has three stages: `build` (Rust, against Fedora's GTK), `base` (the OS) and `release` (`base` with the package manager removed as the last step, [#263](https://github.com/alderlinux/alder/issues/263)). `image/check-no-pkgmgr.sh <image>` tests the last one.

**Groves** is built into the image by a fourth stage, `groves`: it clones the pinned tag of github.com/alderlinux/groves (`GROVES_REF`, with `GROVES_COMMIT` checked against it), builds with `cargo --locked`, and installs under `/usr` (binary, desktop file, icon, metainfo, D-Bus service). It is not on Flathub (owner decision, 11 December 2026), runs unsandboxed and updates with the OS. `podman.socket` is enabled for every user (`systemctl --global`). `image/check-groves.sh <image>` tests it. To update Groves, change `GROVES_REF` and `GROVES_COMMIT` together.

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

## GNOME's everyday apps

Issue #281. Alder ships GNOME's everyday suite so a fresh install is complete, minus every app Alder will own: **Alder ships no stand-in** (owner decision, 12 December 2026), so Files (Nautilus), Text Editor, System Monitor and Mission Center, and any terminal are left out until Alder Files, Editor, Monitor and Terminal ship (#298, #296, #288, #297); the image may simply lack them meanwhile. The split of the rest follows Bluefin's: an app is a **package** when it needs the host or must work before the first network connection, and a **preinstalled Flathub Flatpak** (`rootfs/usr/share/flatpak/preinstall.d/alder.preinstall`, installed once after first boot by `alder-flatpak-preinstall.service`, never reinstalled after a user removes it) otherwise, so it updates independently of the image.

| Need | App | Delivery | Why |
| --- | --- | --- | --- |
| Files, text, system monitor, terminal | none: Alder's own apps will cover them | not shipped | No stand-ins (#298, #296, #288, #297). File choosers do not need Files: the portal's (KDE's, GTK's as fallback) and GTK's own dialog work without it; nothing in the image depends on Nautilus (checked: it is not pulled in) |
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

Services these apps expect from GNOME Shell's session, and what the image does about each:

| Service | Used by | Provided by | Outside GNOME |
| --- | --- | --- | --- |
| gvfs (fuse, MTP, SMB, NFS, GOA, gphoto2, AFC) | Files, every chooser | gvfs packages, D-Bus activated | Works as is |
| evolution-data-server | Calendar, Contacts (their Flatpaks talk to the host's `org.gnome.evolution.dataserver.*`), later the clock's calendar (#177, #236) | package, user units activated on demand | Works; it asks for secrets through the Secret Service |
| GNOME Online Accounts | Calendar, Contacts, Files (cloud) | `gnome-online-accounts` and its `-gtk` launcher | Adding an account has no GNOME Settings page to start from; until Alder Settings (#283) offers it, accounts are added from Calendar's and Contacts' own dialogs or `gnome-online-accounts-gtk` |
| Secret Service | GOA, EDS | `gnome-keyring` | Plasma's KWallet can also answer; two providers racing for `org.freedesktop.secrets` is the thing to watch on a real desktop |
| geoclue | Weather, Maps | `geoclue2` with its demo agent | GNOME Shell is the authorising agent; here `geoclue-demo-agent` autostarts (`NotShowIn=GNOME`, so it runs in Alder's session) and approves every request, so the location portal's own prompt is the only gate |
| localsearch (tinysparql) | Music, Files search | package, user units activated on demand | Works; indexes `~/Music` and the other XDG folders by default |

Image size: the old GNOME set (Files, Text Editor, System Monitor and the rest) installs 750 packages and 2.45 GiB under `/usr` including the base; this one installs 796 packages and 2.72 GiB, a delta of **+46 packages and +283 MiB installed** (measured with `dnf install` on `fedora-bootc:45`, Containerfile package lists only). The Flatpaks are not in the image: about 1 GB of GNOME runtime and apps is downloaded to `/var` after first boot.

Needs a real desktop: whether every app opens from the launcher with its icon, follows Alder's colours and light/dark, whether the file choosers of the Flatpak apps work with no Files app, the geoclue and location-portal flow, GOA sign-in, and Camera.

## Drivers

Owner decision, 11 December 2026: there is **one image for everyone**. The NVIDIA driver and the proprietary Wi-Fi and Bluetooth drivers and firmware people need are in it; there is no `-nvidia` variant. On a machine without the hardware the modules do not load and nothing runs.

| What | How | Why |
| --- | --- | --- |
| NVIDIA kernel modules | NVIDIA's **open** modules (`nvidia`, `nvidia-drm`, `nvidia-modeset`, `nvidia-uvm`, `nvidia-peermem`), built from [negativo17's `nvidia-kmod` SRPM](https://negativo17.org/nvidia-driver/) in the `kmods` stage of the `Containerfile`, against the image's exact kernel | Universal Blue prebuilds kmods in separate images (`ublue-os/akmods-*`) for *their* kernel; Alder uses Fedora's own `fedora-bootc` kernel, which would drift from theirs. Building in our own stage means the kernel and modules cannot disagree. A kmod RPM requires `kernel-uname-r` of one kernel, so a mismatch fails the build, and `check-kmods.sh` checks again on the finished image |
| NVIDIA userspace | negativo17 `nvidia-driver` (GL, EGL, EGL-wayland, GBM, Vulkan), `nvidia-driver-cuda` and `-cuda-libs` (`nvidia-smi`, `libcuda`, NVML, NVENC/NVDEC), `libva-nvidia-driver` | Same version as the modules (checked). KWin Wayland needs GBM, EGL-wayland and `nvidia-drm.modeset=1`, set in `modprobe.d/alder-gpu.conf` (an option, not a kernel argument: it only applies when the module loads) |
| Older NVIDIA cards | **Maxwell, Pascal and Volta (GTX 7xx to 10xx, Titan V) keep nouveau** (NVK for Vulkan). The open modules do not support them and NVIDIA's current branch no longer builds for them | The `nouveau` module is not blacklisted. It is replaced by `/usr/libexec/alder-gpu-guard`, which refuses to load nouveau only when an NVIDIA display device matches the `nvidia` module's aliases *and* the module can load (no lockdown, or its signer is in the kernel's keyring). So Turing and newer use `nvidia`; older cards, non-NVIDIA machines and Secure Boot machines that have not enrolled the key keep today's behaviour. The package's own `blacklist nouveau` file is deleted from the image |
| Containers | The GPU libraries are in the image. `nvidia-container-toolkit` is **not**: it is not in negativo17 or Fedora, only in NVIDIA's own repository | GPU in Groves is a follow-up: add NVIDIA's repository for one package and a CDI-generation unit |
| Broadcom Wi-Fi | `kmod-wl` built in the same stage from RPM Fusion's `wl-kmod`, plus `broadcom-wl`. ssb, bcma, b43, b43legacy and brcmsmac are blacklisted so `wl` wins. **`brcmfmac` is not**, though the stock package blacklists it: it drives newer chips that `wl` does not | |
| Wi-Fi and Bluetooth firmware | Fedora's `linux-firmware` subpackages: Intel (`iwlwifi-dvm/mvm/mld`, `iwlegacy`, `iwlbluetooth`), Atheros, Realtek, MediaTek, Broadcom (`brcmfmac`), Marvell/NXP, TI, Atmel, Libertas | The `fedora-bootc` base installs without weak dependencies and lacked the Intel Wi-Fi and Bluetooth ones |
| Media codecs | RPM Fusion: `mesa-va-drivers-freeworld` (H.264/HEVC VA-API on AMD), `intel-media-driver`, `libavcodec-freeworld` (full codecs for Qt/KDE and native apps) | What Bluefin ships by default |

**Size** (local, uncompressed, release image): 4.35 GB before, 5.93 GB after, **+1.58 GB**. Of that about 1 GB is NVIDIA userspace and firmware (`nvidia-driver-libs` 383 MB, `-cuda-libs` 469 MB, `nvidia-kmod-common`'s GSP firmware 108 MB, `nvidia-driver-common` 133 MB, compressed sizes), about 100 MB is Intel Wi-Fi and Bluetooth firmware, 95 MB is the VA-API drivers. The CUDA libraries are the one piece that could go (they also hold NVDEC/NVENC, which `libva-nvidia-driver` needs). Updates still transfer only changed layers.

Not included: 32-bit libraries (Steam and Wine arrive as Flatpaks, which bring their own NVIDIA GL extension; **its version must match the driver**, which negativo17 may bump before Flathub follows), the closed-module NVIDIA branch, Optimus switching tools.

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
