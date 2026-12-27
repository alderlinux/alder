---
rfc: "2026-12-10-base-image-and-updates"
title: "Fedora bootc base image and the update model"
status: draft
implementation: in-progress
authors: [Claude]
created: 2026-12-10
updated: 2026-12-18
issue: https://github.com/alderlinux/alder/issues/3
milestone: "Phase 0: prove it"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Fedora bootc base image and the update model

## Summary and motivation

Alder is one container image. It derives from Fedora's `bootc` base, adds the desktop from Fedora's repositories and Alder's own binaries, and is built in CI. An installed machine pulls a new image in the background, verifies it, stages it beside the running one and switches at the next restart. The previous image stays on disk, and going back to it is one click.

Alder does not build an operating system from source, does not ship its own kernel, and does not run its own Secure Boot chain. Someone else carries the kernel, the security updates, the firmware and the signed bootloader; Alder maintains a `Containerfile`.

This is the decision everything else stands on, and it is costly to reverse once machines are installed.

## Observable behaviour

**For a user.** The system updates itself quietly. One notification says a new version is ready: "Downloaded and verified in the background. It applies the next time you restart; 26.11.3 stays available to roll back to." Restarting is the user's choice. Settings → System Updates shows the running version, the one waiting and the one to roll back to, with a Roll back button. Apps update separately through Flatpak and never block or are blocked by a system update. There is no package manager for the host.

**For a maintainer.** The whole OS is [`image/Containerfile`](../../image/Containerfile) and the files under `image/rootfs/`. A change is a pull request; CI builds the image and runs `bootc container lint`. `/usr` is the image. `/etc` holds configuration, merged per deployment. `/var` and `/home` are the machine's own state and are never shipped by an update.

**What an update can and cannot undo.** Rolling back restores the previous `/usr` and its `/etc`. It does not roll back `/var` or `/home`: documents, Flatpak apps, groves and settings stay as they are. Rollback is for a bad system image; it is not a backup.

## Claims and acceptance tests

The update decisions are the machine `alder_kernel::update::step`, driven by `alder-update-core`. Claims (full statements in [verification.md](../verification.md)):

| Claim | Statement | How |
| --- | --- | --- |
| U1 `verify_before_stage` | An image is staged only after its signature has been verified for that same digest. | Proved |
| U2 `known_good_retained` | In every reachable state a deployment that has booted successfully is retained, and no command removes or unpins it. | Proved as a step invariant; modelled with reboot and power loss between steps |
| U3 `interrupt_is_safe` | An interrupted download or verification leaves the booted deployment and the rollback target unchanged. | Proved |
| U4 `rollback_not_reoffered` | After a rollback from an image, that image is not offered again until a different one is published or the user asks. | Proved |
| U5 `one_notification` | Each staged image raises at most one notification. | Proved |

Assumed, not proved: that bootc carries out its commands, that the registry serves the bytes a digest names, and that signature verification is sound.

Acceptance tests (the A → B → A drill, in one disposable UEFI VM, later in CI):

1. Install A. Sign in. `bootc status` names A by digest. Create a file in the home directory and change a setting in `/etc`.
2. Publish B with a visible version marker. A finds B. Interrupt the download: A is still usable and still running A.
3. Complete the update. A stages B and says so once. Restart: the machine boots B; the file is intact; the setting is as merged.
4. Roll back. The machine boots A; the file is intact. A does not offer B again.
5. Publish C. A offers C.
6. Tamper with a staged image's signature or point the machine at an unsigned image: it is refused and the running system is unaffected.

## Design and boundaries

### The base

`FROM quay.io/fedora/fedora-bootc:<release>`, pinned by digest in the `Containerfile` and moved by a reviewed change. What was probed on 9 December 2026 in the Fedora 45 base and its repositories: bootc 1.17.1, kernel 7.3.8, systemd 262, and packages for Flatpak and Podman; on 10 December, KWin and Plasma's services at 6.8.4, GTK 4.24, libadwaita 1.10 and gtk4-layer-shell 1.3 ([landscape](../landscape.md#fedora-atomic-and-bootc)).

What Alder adds: KWin and the Plasma session services it needs, without Plasma's shell; GTK 4, libadwaita and GNOME's everyday apps; audio, network, Bluetooth, power and firmware services; Flatpak with Flathub as a remote; Podman; fonts; Alder's binaries from a build stage; Alder's identity (`os-release`, branding) and defaults under `/usr`.

What Alder removes or masks: Fedora's branding and release packages, as its trademark guidelines require for a derived image; `bootc-fetch-apply-updates.timer`, which applies and reboots on its own.

### Rules for the image

- Packages come from Fedora's repositories. Anything else (a COPR, a third-party repository, a build stage for software Alder does not write) needs an accepted issue or RFC naming the source and why. Review the [actual inventory](https://github.com/alderlinux/alder/issues/1117), not the withdrawn Ghostty proposal.
- Nothing that may not be redistributed is in the image. Proprietary drivers, firmware and codecs whose licences allow redistribution are accepted, from RPM Fusion and negativo17 as well as Fedora.
- Defaults ship under `/usr` (`/usr/lib`, `/usr/share`), with `tmpfiles.d` entries for anything needed under `/var`. A build step never leaves content in `/var`, `/run` or `/tmp`.
- The image must pass `bootc container lint` with no warnings by the end of Phase 0.
- No Alder code depends on which bootc backend is underneath.

### Boot chain

Now: bootc's ostree backend with GRUB and bootupd, as Fedora Atomic ships. The design relies on Fedora's shim and signed kernel. Secure Boot, including the modules Alder ships, still needs qualification on the exact candidate. Disk encryption is LUKS2, set up by the installer.

### Disk layout: btrfs, with home in its own subvolume

Decided by the owner on 10 December 2026. The disk is one LUKS2 volume holding one btrfs filesystem, with separate subvolumes for the root and for `/var/home`, mounted with zstd compression. It is the layout Fedora's Atomic desktops are installed with ([#253](https://github.com/alderlinux/alder/issues/253)).

- **The split is the guarantee.** Reinstalling Alder over an existing installation, or rebasing to another image, must never touch home. The installer replaces the root subvolume and leaves the home subvolume alone, and the update drill is shown not to touch home.
- **Why a subvolume and not a partition.** Both keep home apart. Subvolumes share the disk's free space, so nobody has to guess at install time how much the system and how much home will need, which matters on a machine whose groves and container images grow in home.
- **Why btrfs.** It is what Fedora's Atomic desktops ship and test, so Alder stays on the path its base walks. Compression costs little and saves space and writes. Checksums catch a failing disk. And it makes snapshots of home possible later: before a grove is reset, or before a large update ([#255](https://github.com/alderlinux/alder/issues/255)).
- **The caveat: files rewritten in place.** Copy-on-write fragments virtual machine disk images and database files. Their directories are marked no-copy-on-write (`chattr +C`) before the files are created; such files are then neither checksummed nor compressed. Alder sets this for the places it knows (the virtual machine images of GNOME Boxes and libvirt) and documents it for the rest. Whether container storage needs it is measured, not assumed.
- **Drilled, 10 December 2026 ([#256](https://github.com/alderlinux/alder/issues/256)).** `bootc install to-disk --filesystem btrfs` (bootc 1.17.1) makes: a GPT disk with a BIOS boot partition, a 512 MiB EFI partition (vfat) and the rest as one btrfs filesystem labelled `root`, mounted at `/sysroot`, with `/boot` and `/var` as bind mounts of directories in it; ostree's deployments live under `/ostree/deploy/default`, the machine's `/var` under `/ostree/deploy/default/var`. The root `/` is a composefs overlay read-only. A → B → A passes on it, unchanged from XFS, and a file in `/var/home` survives upgrade and rollback ([log](../evidence/phase0/drill-btrfs.log)). The `/boot` generator mask turned out not to be needed: with `systemd-gpt-auto-generator` active the CI drill passes on btrfs and on XFS (an idle `boot.automount` sits over `/boot`; the EFI partition is never mounted), so the recipe no longer carries it. The LUKS2 layout, which adds a `/boot` partition, is not yet drilled.
- **What `bootc install to-disk` does not do, and the installer must.** (1) **A separate `/var/home` subvolume.** bootc makes no subvolumes at all: everything is in the top-level subvolume (id 5). The drill creates `ostree/deploy/default/var/home` as a nested subvolume after the install and copies the image's `/var/home` into it; the installer does the same, and reinstalling replaces `ostree/deploy/default/{deploy,…}` and `/boot` and never that subvolume. (2) **A `root` subvolume.** Fedora's Atomic installs put the system in a `root` subvolume (`rootflags=subvol=root`). bootc 1.17.1 has no option for it, so Alder's layout is "top level for the system, a subvolume for home" until bootc offers one; the guarantee that matters (home is separate and is never rewritten) holds. (3) **Compression.** bootc sets no mount options; `--karg=rootflags=compress=zstd:1` puts `compress=zstd:1` on `/sysroot` and `/var` (checked with `findmnt` after boot). Level 1 is the default choice for a root that is written often; the level is a tuning item for the hardware matrix. (4) **LUKS2** is not exercised by the drill.

Later: a signed unified kernel image, systemd-boot and bootc's composefs backend, which seals the root filesystem's digest into the boot chain. bootc's documentation still lists gaps in that backend and Fedora's sealed desktop images were test builds with test keys in April 2026 ([landscape](../landscape.md#fedora-atomic-and-bootc)). Alder adopts it when Fedora ships it by default.

### alder-update

| Part | Tier | Does |
| --- | --- | --- |
| `alder_kernel::update` | kernel | `step(state, event) -> (state, command)`. States: idle, checking, downloading, verifying, staged, awaiting first boot, rolled back, failed. |
| `alder-update-core` | core | Drives the machine; the `Deployments` port (status, fetch, stage, roll back) and the `Registry` port; release metadata and notes; the persisted record of what was offered and rolled back. |
| `alder-update` | edge | A system service that implements the ports with bootc, a per-user agent that raises the notification, and the Settings page. Flatpak updates run on their own timer and are only reported here. |

The service checks on a timer and when the network comes up, respects metered connections and battery, and never restarts the machine. A restart applies what is staged. After the first boot into a new image, a health check (the session reached the desktop and stayed up) marks it known-good; an image that fails to reach the greeter falls back through the bootloader's retained entry.

### Rebasing

Fedora releases twice a year. A rebase is an ordinary image change: move the base tag and digest, rebuild, run the drills and the hardware matrix on a testing channel, then promote. Alder supports only the current image; there is no long-term branch.

## Compatibility and reversibility

An installed machine tracks an image reference in a registry. Changing the base distribution later would mean publishing an image built differently under the same reference, which bootc allows as long as the image is a valid bootc image; user data in `/var` and `/home` carries over, system configuration in `/etc` may not. It would be a major release with its own drill. Changing the registry location requires machines to follow a redirect or a final image that switches them. Both are possible; neither is cheap. The reference chosen for the first public beta is effectively permanent ([releases and signing](2026-12-10-releases-and-signing.md)).

## Alternatives

| Alternative | Verdict |
| --- | --- |
| **BuildStream and the Freedesktop SDK** (GNOME OS, Bluefin Dakota) | Rejected for a tiny team: Alder would own build recipes and security updates for everything outside the SDK, and for its desktop stack. Reproducibility is the real benefit; pinning the base digest and the package set gets most of it. |
| **A kernel from another distribution** | Rejected: it splits the hardware stack across two vendors. |
| **Arch, mkosi and systemd-sysupdate** (KDE Linux) | A good second choice. A rolling base moves qualification onto Alder, and the tooling for derived images is less finished. |
| **NixOS** | Atomic and proven. The result is a NixOS configuration more than an appliance image, and the learning curve becomes a hiring filter. |
| **Universal Blue's images as the base** | Would save work on codecs and hardware enablement, at the cost of a second upstream between Alder and Fedora. Worth borrowing from, not deriving from. |
| **Debian or Ubuntu** | bootc support is unofficial. |
| **systemd-homed for home directories** | Not adopted (owner, 10 December 2026). A homed home is frozen on suspend, which does not fit groves running in it; its LUKS loopback file adds overhead under container storage; SSH cannot reach a user who is logged out, because the home is locked; and it is barely tested with KDE's login manager. Home in its own btrfs subvolume gives the split between system and user data without it. Revisit after 1.0 ([#254](https://github.com/alderlinux/alder/issues/254)). |
| **XFS or ext4, with home on its own partition** | Keeps home apart just as well, and is what the first drill ran on. It fixes the sizes of system and home at install time, has no snapshots and no compression, and is not what Fedora's Atomic desktops ship. |
| **rpm-ostree with client-side layering** | Lets users add host packages, and breaks `bootc upgrade` when they do. Alder's answer to "I need a package" is a grove. |

## Evidence and rollout

**18 December, private installer, not the loopback drill.** [Two cold boots](../evidence/first-boot/deployment.md) showed LUKS2, distinct root and home Btrfs subvolumes and a read-only OS overlay. Anaconda's filesystem handoff differs from the earlier `bootc install to-disk` drill. The installed configuration requested zstd, but effective mounts lacked compression and the remount unit failed ([#1110](https://github.com/alderlinux/alder/issues/1110)). The marker survived power-off, **not** a tested reinstall or signed upgrade. The booted OSTree commit's local manifest digest matched the embedded representation; the recorded testing origin did not serve the installation. No trust or recovery pass follows.

Observed on 9 December 2026: an earlier recipe on the same base, with a different desktop package set, built and passed `bootc container lint` with three warnings ([image/README.md](../../image/README.md)). Observed on 10 December 2026, in a development form of the current recipe (Fedora bootc 45 with Fedora's KDE desktop group and Plasma Login Manager): it built (1,074 packages), passed `bootc container lint` with four warnings, was installed to a disk image with `bootc install to-disk --via-loopback`, and booted in a virtual machine to Plasma's first-boot screen. In the same form, on the same day, the update drill passed in the virtual machine: A installed, `bootc upgrade` to B (4 changed layers, 2.8 kB fetched), a restart into B, `bootc rollback`, a restart into A. The drill found one fault first. On a disk installed with `bootc install to-disk`, `systemd-gpt-auto-generator` mounts the EFI partition over `/boot`; `ostree-finalize-staged` then fails at shutdown ("Remounting /boot read-write: Invalid argument") and the staged update is dropped without a word, so the machine restarts into the old image and nothing says why. That reading was not reproduced later (see the 11 December entry below), and the recipe no longer carries the mask. That is exactly the kind of failure claim U1 exists to catch, and it was silent, so the drill stays in CI and in release qualification ([#252](https://github.com/alderlinux/alder/issues/252)). The recipe in the repository adds GTK's layer-shell library and GNOME's apps to that base and has not been built in that form. Not done: nothing has been pushed or signed; the drill used unsigned images from a local registry, and has not yet covered a file surviving both transitions, an interrupted download or a tampered image.

Rollout is Phase 0's M0.1 and M0.2 ([Phase 0 epic, #16](https://github.com/alderlinux/alder/issues/16)), then M1's background staging and M2's Settings page ([image and updates epic, #17](https://github.com/alderlinux/alder/issues/17)).

## Unresolved questions

1. Which Fedora release does the first public beta track, and how long after a Fedora release does Alder rebase?
2. Does the health check after first boot need to be more than "the session stayed up for a minute"?
3. How are metered connections detected reliably?
4. Should the previous deployment be pinned so that two updates in a row cannot push the last known-good image off the disk? Claim U2 says yes; confirm bootc's retention makes it possible.

## Decision log

2026-12-09: Owner adopted the plan: a Fedora bootc image, no source-built OS, Fedora's kernel and boot chain, sealed boot deferred.

2026-12-10: Owner: the root filesystem is btrfs inside LUKS2, with separate subvolumes for the root and `/var/home` and zstd compression, as Fedora's Atomic desktops have, so that reinstalling or rebasing never touches home. Directories of virtual machine images and databases are marked no-copy-on-write. Snapshots of home are a follow-up. systemd-homed is not adopted; revisit after 1.0.

2026-12-10: The A → B → A drill passed in a virtual machine with a development image, after it found that a staged update was dropped when the EFI partition was mounted over `/boot`. The recipe masks `systemd-gpt-auto-generator`.

2026-12-11: The CI drill, run with `systemd-gpt-auto-generator` active on btrfs and on XFS, passes, and shows the EFI partition is never mounted over `/boot`. The mask is removed; the drill asserts that `/boot` is not the EFI partition and that `ostree-finalize-staged` succeeded, and each assertion has been seen to fail ([#286](https://github.com/alderlinux/alder/pull/286)). The 10 December observation was not reproduced.

2026-12-10: This text drafted from that plan. Not yet accepted.

2026-12-27: The end-to-end update experience (`alder-updated`, clickable notification, Settings → System Updates unifying Core OS, `fwupd` firmware, and quiet Flatpak/VS Code status) is specified in draft [Unified system updates](2026-12-27-unified-system-updates.md).
