# Offline deployment: compare the same ISO at two memory sizes

Private [#1065](https://github.com/alderlinux/alder/issues/1065) diagnosis, not media for distribution. This continues the [failed installation](rehearsal.md) with the same source commit, **not** the same ISO as that earlier report. No physical disks, guest network, host shares, SSH, forwarded services, development overlay or changes to the installed payload. All credentials and files are disposable. Public evidence omits digests, account fields, serials and raw logs.

A [later diagnostic run](#deployment-space-error--december-19) on different bytes observed a `/var/tmp` path and a no-space error on the same bootc output line. The earlier two-memory-size comparison below is not that test.

## What changed

The December 15 comparison used **one** independently inspected, uninstrumented image built in the disposable Fedora builder from the `release` target at `8198625` with the [separate installer runtime](../../../tools/first-boot/runtime) at `0d10aa8`. The payload was built with `--layers=false`. The ISO is 4,453,496,832 bytes. That is neither an installed size nor the scratch space needed while deploying a layer. The [inspection](media.md#two-manifest-representations) checked the original and local manifests, configuration and 67 ordered layers. The largest declared uncompressed layer is **5,300 MiB** rounded down (layer 66 of 67); the last layer is only 94 MiB rounded down.

Use a new no-NIC, four-vCPU x86-64 KVM guest, host CPU, q35, plain OVMF with fresh variables, read-only DVD, 64 GiB blank Virtio target and 16 GiB [EFI bystander](rehearsal.md#independent-efi-bystander). This is a private adaptation of the [manual rehearsal](../../../tools/first-boot/README.md), not the stock TCG command. Keep `inst.noshell`, local WebUI, an ordinary account and encrypted automatic layout. Neither disk is preselected. Review the plan manually. Change only guest RAM between configurations; independently verify the ISO and repeat cancellation before committing on fresh disks. Do not identify a target from disk order.

- **6 GiB:** cancellation passed, then deployment failed again. The bystander comparison and second independent boot passed. The target did not reach a working system.
- **32 GiB:** cancellation passed and the WebUI reported successful installation. The run interrupted after media shutdown, before the original operator completed the disk comparisons. On December 18 the remaining private media and bystander matched the original byte counts and SHA-256 records. The bystander booted alone with new firmware variables. This post-interruption check cannot attest continuous custody or prove that the installed account worked. A separate run starts over below.

The [containers-storage reader](https://github.com/podman-container-tools/skopeo/blob/v1.25.1/vendor/go.podman.io/image/v5/storage/storage_src.go#L156-L203) materializes a layer in a temporary file. That makes live scratch capacity worth investigating, but the comparison **does not identify a failing syscall, distinguish out-of-space from memory pressure, or establish a RAM minimum**. Do not diagnose a registry failure from the network notice about error reporting. Test lower-memory machines separately rather than dropping encryption, drivers or codecs.

## Fresh rehearsal · December 18

QEMU 10.2.1, KVM and plain OVMF 2025.11, 32 GiB. Rechecked the candidate against the builder’s independently recorded size and SHA-256 and checked the inspection receipt against the same payload. Each guest got its own verified copy. Only the local virtual display was used for input. Fresh variables for every independent boot. The firmware test used a read-only bystander with no other drives and required its embedded marker as well as a successful emulator exit.

**Cancel.** With no NIC, the installer allowed continuing from the empty network page. It identified itself as Fedora 45 pre-release, not Alder ([#1043](https://github.com/alderlinux/alder/issues/1043)). The destination picker offered only the two differently sized drives, not the DVD. The reviewed plan contained EFI, ext4 `/boot` and two encrypted Btrfs subvolumes on the 68.7 GB target only. **Reboot** before commitment left both entire files, sizes and inodes unchanged. The bystander booted independently before and after. Discarded the guest, disks, firmware variables and temporary ISO copy.

**Install.** Started over with a blank disk and a newly created, independently booted bystander. No preselection. Confirmed the same target-only storage plan as cancellation, encryption and local account, then chose **Erase data and install** at 15:08 UTC. The WebUI showed LUKS creation, then deployment (67 layers, 7.7 GB). By 15:18 it showed **Successfully installed**, still describing Fedora Linux 45. Chose **Reboot** to end the media run. That message and the emulator exit are separate from the checks below.

**Disk independence.** After the installer exited, both files had the original sizes and inodes. The target hash changed. The full bystander SHA-256 still matched and its independent EFI marker passed a second time. Removed the DVD and bystander before starting the target alone. Repeated the target-only start with another fresh copy of the firmware variables after a guest-initiated power-off. No saved EFI entry or VM state was reused.

## Two installed logins

- **First cold boot.** GRUB listed Alder. Entered the temporary volume passphrase. Plasma Login Manager offered **Plasma** initially ([#1111](https://github.com/alderlinux/alder/issues/1111)). Explicitly chose **Alder**, then entered the local account password. Welcome, wallpaper and the taskbar appeared. From an ordinary local VT, `id -u` returned 1000 and `getenforce` returned Enforcing. The user workspace target, taskbar, launcher, Quick Settings, wallpaper and Podman socket were active; one KWin Wayland process and no `plasmashell`. No failed user units. Only loopback was present. The development login, its autologin file, development key directory and this user's authorized-keys file were absent. These checks do not certify system-wide access policy.
- **Logout.** Wrote a synthetic marker under home and verified its contents. Left the VT. The locked desktop accepted the account password. Closed Welcome, chose Quick Settings → Power → Log out, saw the greeter with Alder selected and used its Shut Down control.
- **Second cold boot.** Entered the volume passphrase again. Alder was still selected. Signed in with the ordinary password; Welcome and the taskbar returned. Verified the active workspace target, enforcing SELinux and the home marker contents. Shut down using Quick Settings after the checks below. Both cold VMs exited cleanly. The display container, credential tmpfs, disks, private ISO copy and firmware variables were discarded.

**Which image?** `bootc status --json` required root in this session. Did not elevate. `ostree admin status` identified one booted deployment. For its commit, read `ostree show --print-metadata-key=ostree.manifest-digest` locally. Compared the full value with the independently inspected **local** manifest by hashing the quoted, newline-terminated metadata output and the corresponding expected representation separately. They matched. The single deployment origin file contained `ghcr.io/alderlinux/alder:testing`, the [temporary update reference](../../installer-anaconda.md#minimal-prototype). This is not evidence that the registry served the install or that an update would work. Keep the original release manifest, embedded local manifest and update reference distinct. Direct `bootc status` confirmation, independent review and negative source controls remain open.

**Layout fails [#253](https://github.com/alderlinux/alder/issues/253).** `lsblk` showed one LUKS2 partition with Btrfs on the decrypted device, FAT32 EFI and ext4 boot. `findmnt -T` showed `/` as a read-only overlay, `/sysroot` as read-only Btrfs and `/var/home` as writable Btrfs. The latter two shared the device but had distinct subvolume IDs. `/home` resolved to `/var/home`. Two fstab entries requested zstd, for `/` and `/home`, but neither effective Btrfs mount showed compression. On **both** boots `systemd-remount-fs.service` failed; local journal classification: overlay reconfiguration rejected an option change. Home still lacked compression on boot two. Investigate the first Btrfs mount and the remount separately in [#1110](https://github.com/alderlinux/alder/issues/1110); do not assume one caused the other.

## Offline spot checks, not a desktop pass

On the second login, opened the Launcher from the taskbar, typed `calculator`, pressed Enter and evaluated `6*7` → `42`. Quick Settings showed no Wi-Fi or Bluetooth. Its gear opened KDE System Settings; the Bluetooth page correctly reported no adapters. Welcome described a beta and used the same missing icon for multiple entries ([#1112](https://github.com/alderlinux/alder/issues/1112)). `command -v` found no `alder-terminal`, `alder-files` or `alder-editor`. From the VT, `xdg-mime query default` returned Loupe for PNG and Papers for PDF, no answer for directories, plain text or HTTPS. This is not a graphical open test. The VT used for observations is **not** an installed graphical terminal. The [desktop inventory](desktop-inventory.md) and [#1105](https://github.com/alderlinux/alder/issues/1105) remain open work.

**Native software decode.** As the ordinary user, offline, generated short synthetic streams and decoded them through pipes. Both Bash pipeline statuses were zero for each of H.264, HEVC, AV1, VP9, AAC, FLAC, MP3, Opus and AC-3. A deliberately invalid encoder returned two nonzero statuses. Reproduction:

```bash
f() { timeout 20 ffmpeg -nostdin -v error -xerror -abort_on empty_output "$@" 2>/dev/null; }
p() {
    f -f lavfi -i "$1" -c "$2" -threads 1 -f nut - | f -threads 1 -i - -f null -
    echo "$2 ${PIPESTATUS[*]}"
}
for c in libx264 libx265 libaom-av1 libvpx-vp9; do p testsrc2=s=64x64:d=0.1 "$c"; done
for c in aac flac libmp3lame libopus ac3 invalid; do p sine=d=0.1 "$c"; done
```

RPM queries found the native codec and VA driver packages, NVIDIA libraries, Broadcom wireless and the checked graphics, audio and wireless firmware groups. `modinfo -F vermagic` matched the running kernel release for `nvidia`, `nvidia-drm`, `nvidia-modeset`, `nvidia-uvm` and `wl`. Zram swap was present. The Flatpak extra codecs runtime was not installed offline. No claim of module loading, device support, accelerated or graphical playback, Flatpak playback or [hardware qualification](https://github.com/alderlinux/alder/issues/590).

**Verdict:** this private configuration can deploy offline and sign in twice. It does not resolve the smaller guest's failure, establish a minimum memory requirement, pass the complete desktop walk, or qualify a public image. No Secure Boot, signed updates, rollback, reinstall or physical-device testing.

## Deployment space error · December 19

**A 6 GiB offline guest reached software installation and reported no space on a line naming `/var/tmp`.** This is a failure, not a successful installation with a reporting problem. The WebUI's network warning was about sending an error report.

Used the [independently inspected 4,466,049,024-byte diagnostic ISO](../../../tools/first-boot/README.md#pre-commit-webui-check-19-december-2026), not the December 15 ISO. Same release source at `8198625`, `--layers=false`, separate test-only live observer, no observer in the release. Its largest declared uncompressed layer was **5,321 MiB**, layer 66 of 67. Used a private four-vCPU KVM adaptation with fresh plain OVMF, a read-only installer DVD, no network or host shares, `inst.noshell`, local WebUI and the fixed 64/16 GiB SCSI pair. No console screenshots or raw logs. The earlier headless check did not authorize this attempt.

1. **Fresh cancellation.** Rechecked the media and booted the synthetic bystander independently. A live operator confirmed `OBSERVER_STARTED`, `LOG_OPEN` and `MODULE_INIT` on the dedicated output-only VT8. Returned to Welcome. No network, no preselection, only the two expected disks. Matched both full WWNs and capacities before and after rescan, and the blank target again on its selected card and at final review. Rebooted before erasure. Both whole files, sizes and identities matched and the bystander booted independently again. Only then recorded cancellation for these bytes and this profile.
2. **Fresh installation.** Started over with new disks, verified the same media, cancellation record, bystander boot and all three live readiness labels. Repeated the disk checks. The plan named only the blank target: 629 MB EFI, 2.15 GB ext4 `/boot` and encrypted Btrfs `/` and `/home` on one third partition. Used an ordinary disposable account with root disabled. Committed at 23:18 UTC. Storage configuration completed. The WebUI reported 67 layers and 7.7 GB during software installation, then a critical error by 23:21.
3. **Live observation.** The operator read these additional [fixed labels](../../../tools/first-boot/diagnostic/observer.py) in display order. They are not log lines. Each appears at most once; several can come from a single record, ordered alphabetically within it.

   ```text
   DEPLOY_STARTED  COMMAND_STAGE  OUTPUT  LAYERS
   VAR_TMP_BELOW_64_MIB_AFTER_COMMAND_MARKER
   ERROR  GET_BLOB  NO_SPACE  VAR_TMP_PATH  VAR_TMP_PATH_AND_NO_SPACE_SAME_LINE
   ```

4. **After failure.** Returned to the WebUI, confirmed installation failed and chose Reboot. File identities and sizes matched. The target bytes changed, the full bystander hash matched, and the independent read-only EFI boot passed again. Recorded failure, **not** `INSTALLED`. No target boot. Discarded the disposable guests, disks, credentials and diagnostic ISO.

The observer measured less than 64 MiB available to it at live `/var/tmp` after the command marker. Separately, the last label requires a `/var/tmp/` path and a no-space indication **on the same framed bootc output line**. `GET_BLOB` was also observed; it is not a guarantee that all three terms were on one line. This narrows the failure to deployment and makes temporary layer staging the leading explanation. It does not identify the exact layer, syscall, backing mount or exhausted resource, prove that the destination ran out of space, or establish a RAM minimum.

The [storage reader](https://github.com/podman-container-tools/skopeo/blob/v1.25.1/vendor/go.podman.io/image/v5/storage/storage_src.go#L156-L203) copies a layer into a temporary file before returning it. The [large-file helper](https://github.com/podman-container-tools/skopeo/blob/v1.25.1/vendor/go.podman.io/image/v5/internal/tmpdir/tmpdir.go) defaults to `/var/tmp` on Linux unless overridden. Test retaining the existing Containerfile's separate layers rather than combining whole stages. Keep the packages, encryption and verification. Measure the actual largest uncompressed layer and repeat inspection, cancellation, installation and two cold logins on **uninstrumented** media. A build flag or smaller layer alone is not a fix.
