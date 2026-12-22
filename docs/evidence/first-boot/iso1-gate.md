# ISO 1 gate: fresh rerun from build to second cold login

**20 December 2026 · private VM, not release media.** First receipt for [#1104](https://github.com/alderlinux/alder/issues/1104) under #997, on bytes built from `6f79c94` (`ALDER_BUILD=private-6f79c94`). Everything below was done in disposable guests with synthetic credentials. This is a boot observation, not release qualification, and nothing here establishes Secure Boot, signing, updates, rollback, hardware, licensing or redistribution.

## What this run is

The same walk as the [6 GiB scratch retest](scratch.md), rerun end to end from freshly built bytes, with the installed-state checks that run left open. The provisional decisions of 20 December applied: [#1110](https://github.com/alderlinux/alder/issues/1110) and [#1111](https://github.com/alderlinux/alder/issues/1111) are recorded, not gating, and the [#1151](https://github.com/alderlinux/alder/issues/1151) storage check is folded in.

## Build and inspection

- Followed the [private builder procedure](../../../tools/first-boot/README.md#private-builder-inputs-1002) in a disposable KVM Fedora Cloud 45 guest (image checksum signature verified against Fedora's key). The 15 December [builder inputs](builder-inputs.md) no longer resolve in one place: the pinned `fedora-bootc:45` digest is gone from the registry, so the `:45` tag was pulled instead (version 45.20261220.0). **The build is not byte-for-byte reproducible from the older notes.** Image Builder CLI was `latest` at build time.
- Host unit tests (`tools/first-boot`, 102) passed. `image/check-release.sh` passed in the builder. Release payload: 85 layers, `bootc container lint` ran in the final stage (one check skipped, three warnings; the warning text was not reviewed). Runtime: one kernel (7.3.9-300.fc45), Anaconda 45.30, WebUI 90, bootc 1.17.1, `anaconda.target` default, the `var-tmp.mount` unit and enablement matching the checked-in file, absent from the payload. Assembly ran with routing removed (`--network=none`).
- ISO: **4,570,726,400 bytes**. Size and SHA-256 matched between builder, host and the guest `/dev/sr0`.
- Independent inspection in a separate no-NIC guest. **Disclosure:** the first inspector attempt let the CD take boot priority and booted the ISO for about 80 seconds before it was killed. The ISO was read-only and its hash was rechecked, but "not booted" does not hold for that attempt. A fresh guest with the system disk first was used for the results. Findings: one boot entry in each of EFI and BIOS grub (`rd.live.image`, `inst.noshell`, local graphical profile), `enforcing=0` on the live installer command line only, `var-tmp.mount` and its link present, no observer files, root locked, embedded defaults naming a local source and the `ghcr.io/alderlinux/alder:testing` target, kernel identical to the squashfs kernel.
- Embedded store: one image, 85 layers, config identical to the builder's image ID, largest tar 1,751 MiB.

## The #1151 storage observation

On the real medium (the live root is `LiveOS/squashfs.img` itself), Fedora 45 ships no `/etc/containers/storage.conf`. `/usr/share/containers/storage.conf` has everything commented out except overlay `mountopt = "nodev"`. The vendor drop-ins set driver `overlay`; the rootful drop-in sets overlay `mountopt = "nodev,metacopy=on"` **and `additionalimagestores = ["/usr/lib/containers/storage"]`**. That additional store is empty (only lock files). The graph root is the default `/var/lib/containers/storage`, which holds the embedded image.

**The checked-in `tools/first-boot/embedded.py` rejects this real medium** ("additional store"). A private variant that accepts only that exact path when it holds no image JSON produced the result above, so the store itself is sound. This is a defect in the inspector, filed as a new issue; #1151 is not satisfied by this run. The inspector was not loosened in this change.

## Cancel, install, isolation

Profile `--kvm-6g --scsi`, 64 GiB target (WWN ending 1234) and 16 GiB independently bootable bystander (WWN ending 9876). The host was heavily loaded (load average 40 to 78), which slowed the install.

1. **Cancel.** No NIC. No preselected disk. Only the two disks, no DVD; both WWNs and capacities matched before and after rescan. Chose the blank target, whole disk, encryption, local account, root disabled. Final plan named only the target: 629 MB EFI, 2.15 GB ext4 `/boot`, encrypted Btrfs `/` and `/home` on a 65.9 GB partition ([plan](iso1-plan.png)). Rebooted before commitment. The helper confirmed the target unchanged, bystander bytes and independent EFI boot intact, and the cancellation was recorded. **An earlier cancel attempt was aborted** when the display compositor crashed under the QEMU window; the helper failed closed with nothing issued and the run was repeated.
2. **Install.** Same walk, committed 22:34 UTC. Anaconda reported "layers already present: 0; layers needed: 85 (8.1 GB)" and **Successfully installed** about 38 minutes later ([screenshot](iso1-success.png)). The installer still says Fedora Linux 45 ([#1043](https://github.com/alderlinux/alder/issues/1043)). The helper confirmed the target changed, the bystander hash and EFI boot matched, then removed the media and bystander.

## Cold boots (target only, fresh firmware)

**First boot.** Text-mode LUKS prompt (no splash); a dracut line "Failed to start systemd-cryptsetup@luks... not found" appears on the console but unlock worked. The greeter showed Plasma preselected ([#1111](https://github.com/alderlinux/alder/issues/1111), [screenshot](iso1-greeter-first.png)); chose Alder explicitly and signed in. Welcome opened ("26.12 beta"), then the taskbar and wallpaper.

Observed from a text console on the installed system:

- Account is uid 1000 in `wheel`, `sudo` asks for a password, SELinux **Enforcing**, context `unconfined_u:unconfined_r:unconfined_t`. No `alder` account, no `~/.ssh`. Kernel command line has `rw`, `rootflags=subvol=/root`, `rd.luks.uuid`, `boot=UUID`; no `enforcing=0`.
- Layout against #253: `sda1` vfat `/boot/efi`, `sda2` ext4 `/boot`, `sda3` **crypto_LUKS 2** with one Btrfs filesystem (subvolumes `root`, `home`) mounted at `/sysroot`, `/var`, `/etc`, `/var/home`. `/` is the read-only ostree overlay. **No `compress=zstd` on any Btrfs mount** and `systemd-remount-fs.service` **failed** ([#1110](https://github.com/alderlinux/alder/issues/1110) reproduced, not gating).
- Deployment: `ostree.manifest-digest` of the booted commit equals the independently inspected local manifest digest from the medium. `.origin` reference `ostree-unverified-registry:ghcr.io/alderlinux/alder:testing`. `/usr/lib/alder-build` reads `ALDER_BUILD=private-6f79c94`.
- One user unit failed: `plasma-kscreen-osd.service` (start timeout). Alder user services (taskbar, launcher, quick settings, notifications, lock daemon, wallpaper) were running.
- `sshd` is **enabled and listening on 0.0.0.0:22** on the installed system (from the base image; the release Containerfile does not enable it). Effective `sshd_config` was not readable as the user, so password-login exposure was not determined. Filed as a new issue.
- Wrote a marker file in the home directory. Returned to the graphical session from a text console: the Alder lock screen was shown and the account password unlocked it. Quick Settings lock and the desktop logout were **not** exercised in the first boot. Shut down with `systemctl poweroff`; the console showed a normal poweroff with `/etc` and one device-mapper device reported busy at the last unmount stage, which did not block power-off.

**Second boot.** Unlock, then the greeter showed **Desktop Session: Alder** remembered ([screenshot](iso1-greeter-second.png)). Signed in; desktop and Welcome returned. The home marker survived, SELinux Enforcing, `systemd-remount-fs.service` still failed, manifest digest unchanged. Shut down from a text console. Both target guests exited cleanly.

I did not switch the Welcome toggle off, so [#1143](https://github.com/alderlinux/alder/issues/1143) was not re-tested here. The old label and placeholder icons ([#1112](https://github.com/alderlinux/alder/issues/1112)) were visible.

## Not exercised

GUI logout and sign-in without a reboot, Quick Settings lock, the Welcome opt-out, Secure Boot, signed media and update, rollback, network, any real hardware, memory minimum, effective zstd (it was absent), and the effective sshd configuration. The synthetic LUKS and account passphrases were lowercase because the private input daemon could not send shifted keys. Disks, firmware variables, display session, ISO and credentials were discarded. A stale rehearsal directory from 15 December in `/var/tmp` was not mine and was left alone.
