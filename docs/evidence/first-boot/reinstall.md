# Reinstalling over an install, keeping home

**22 December 2026 · private KVM VM, one run.** Receipt for [#1351](https://github.com/alderlinux/alder/issues/1351) and the reinstall box of [#253](https://github.com/alderlinux/alder/issues/253). Synthetic credentials and data, one disposable disk, no real hardware.

**Result: home can be kept, but only by assigning the partitions by hand.** Installing again with **Mount point assignment** kept every test file and the grove. The installer offers no "Reinstall" choice for an Alder install, and **Use entire disk erases home**. Back up first anyway.

## Setup

The public ISO from [alderlinux.dev/download](https://alderlinux.dev/download/), `alder-testing-04ba7cc9f4b4-x86_64.iso`, SHA-256 `57040895958c51a2e6e466499d3be93fddfa1e789cf04e25f5619d188370688a` (checked against the downloaded file). KVM q35 + OVMF, 4 vCPU, 8 GiB, one 64 GiB virtio disk, media on a CD-ROM, no NIC while installing (the same shape as [rc1](rc1-gate.md)). Both installs used the same disk and firmware variables.

First install: **Use entire disk**, **Encrypt my data**, one local account `tester`. Then, connected: signed in to the Alder session, created a Fedora grove `rust` in Groves with its own home, and wrote random files of 10 to 100 MB and two text files (one mode 0600) into `Documents`, `Pictures`, `Projects` and `~/Groves/rust`, recording their SHA-256. SSH was started by hand, with a test key, to drive the guest.

## The reinstall, screen by screen

Booted the same ISO again on the installed disk.

| Screen | Choice | Note |
|---|---|---|
| [Welcome](reinstall/1-welcome.png), [network](reinstall/2-network.png), [date and time](reinstall/3-date-time.png) | Next | Same as a first install; nothing mentions the existing system |
| [Installation method](reinstall/4-destination-locked.png) | **Unlock** | "Destination is encrypted". "Share disk with other operating systems" is preselected and unusable (no free space) |
| [Unlock](reinstall/5-unlock.png) | the disk passphrase | |
| [Installation method](reinstall/6-methods.png) | **Mount point assignment** | The other choices are "Share disk" and "Use entire disk". **No "Reinstall" choice** |
| [Mount points](reinstall/7-mount-points-empty.png) | `/` → `root` | The [device list](reinstall/8-root-device-list.png) shows `home` just above `root`, and **Reformat is already on for `/`**: choosing `home` here would erase home |
| [Mount points](reinstall/9-mount-points-filled.png) | `/boot/efi` → `vda1`, reformat off; `/boot` → `vda2`, **reformat on**; **Add mount** `/home` → `home`, **reformat off** | `/home` is not listed until it is added |
| [Account](reinstall/10-account.png) | the same user name, `tester`, and password | The installer does not know the account exists |
| [Review](reinstall/11-review.png) | tick "I understand that some existing data will be erased", **Apply mount point assignment and install** | `/home` must read **mount**; `/` reads **format as btrfs subvolume**. The old system is called "Generic Linux 45" |
| [Success](reinstall/12-success.png) | Reboot | |

## After

| Check | Before | After |
|---|---|---|
| Disk passphrase | unlocks | the same one unlocks; same LUKS UUID |
| Sign in as `tester` | works | works (uid and gid 1000 both times) |
| `sha256sum -c` over the six recorded files | | all six OK |
| `home` subvolume | ID 256, UUID `9bb22991-c73d-524b-8331-8113ae3cd334` | **same ID and UUID** |
| `root` subvolume | ID 257, UUID `107bed49-b889-b74c-a25e-8198ac27174b` | **new**: ID 258, UUID `56cd82a3-80e5-3f42-bb8d-4a1869288d9b` |
| Owner and mode of `~`, `Groves/rust`, the 0600 file | `tester`; 0700, 0755, 0600 | unchanged; SELinux labels `user_home_dir_t` and `user_home_t` |
| Grove `rust` | running | listed by Groves and Podman, [starts](reinstall/13-groves-after.png), its file reads |

## What is not kept

Everything outside home is in the new `root` subvolume. `/var` and `/etc` start empty, so the account, system settings, saved networks and system Flatpaks do not carry over (the preinstalled apps were downloaded again). By the layout, anything added to the system by hand is gone too; only the account and the apps were observed.

## Which choices erase home

- **Use entire disk.** It removes all partitions; its review lists `/home` as "format as btrfs subvolume".
- Assigning `/` to the `home` device, or turning **Reformat** on for `/home`.

None of these was run over the test files. They are read from the review and mount point screens.

## Why there is no "Reinstall" choice

Anaconda has a "Reinstall Fedora" method that keeps home. Its [web UI source](https://github.com/rhinstaller/anaconda-webui/tree/main/src/components/storage/scenarios/reinstall-fedora) (read at `main`, not at the version in the ISO) shows it only when exactly one existing system is detected whose name contains "Fedora"; this installer names the old system "Generic Linux 45". That is the likely cause, not a proved one.

Making it a guided choice is [#1385](https://github.com/alderlinux/alder/issues/1385).

## Not run

Real hardware, more than one disk, NVMe, a disk shared with another system, Secure Boot, a different user name or a second account (whose numeric ID could then differ from the files'), an ISO newer than the installed system, leaving `/home` unassigned, and reinstalling after an update or with a damaged system.
