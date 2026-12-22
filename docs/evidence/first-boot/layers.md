# Smaller deployment layers on a 6 GiB guest

**Installation failed.** Private #1065 comparison, 20 December 2026. The [diagnostic run](deployment.md#deployment-space-error--december-19) reported a no-space error naming `/var/tmp` during deployment. Test the packaging change on **plain media**, without the observer. Do not boot the failed target or reuse its disks, firmware, installer or cancellation record.

## Build and inspect

Use the [pinned inputs](builder-inputs.md), the [private builder](../../../tools/first-boot/README.md#private-builder-inputs-1002) and the [two-manifest inspection](media.md#two-manifest-representations). The `release` target at `8198625` still installs the same requested software. Build the separate stock runtime at `0d10aa8` with `--layers=false` as before. For the **payload only**, replace `--layers=false` with `--layers=true --no-cache` so the build retains the existing package transactions as separate layers. No change to the Containerfile, package lists, boot options, installer defaults or target layout. The builds resolve upstream dependencies separately; this is not an identical-RPM comparison.

| Private build | ISO bytes | Payload layers | Largest declared tar, MiB rounded down |
| --- | ---: | ---: | ---: |
| December 15 stock | 4,453,496,832 | 67 | 5,300 |
| December 19 diagnostic | 4,466,049,024 | 67 | 5,321 |
| December 20 stock, separate layers | 4,587,450,368 | 85 | 1,751 |

The largest was layer 66 in each build. That is not identification of the particular failing layer. The new ISO is **larger**, not smaller. Keep measuring the largest uncompressed tar, not just the ISO, the last layer or the total software size. None is a RAM requirement.

- Fresh disposable Fedora builder. Verified source archive and loaded base and tool OCI inputs; limited upstream dependency access, including Fedora's updates archive for matching kernel headers. Disconnected routing before assembly. Checked Anaconda 45.30, WebUI 90 and bootc 1.17.1. Checked selected codec, firmware, CJK font and driver RPMs, NVIDIA userspace/module version and NVIDIA and Broadcom module kernel versions. Not a device or playback test.
- Reconciled build IDs and manifest digests. Separate no-NIC inspector with read-only ISO: verified size and SHA-256, both boot entries, `inst.noshell`, graphical Fedora profile, embedded defaults, no observer, one local source, original and local manifests, configuration, all ordered diff IDs against the builder and the local storage parent chain. The installed update reference is not the install source. Discarded the builder and inspector.

## Cancellation

Used a private adaptation of the [two-disk helper](../../../tools/first-boot/README.md#verified-two-disk-rehearsal-1103), not the default TCG or 32 GiB KVM command. Four host vCPUs, KVM, **6 GiB**, q35, fresh plain OVMF, read-only DVD, no NIC, no host shares or forwarding. Fixed 64/16 GiB synthetic SCSI pair. Rechecked the ISO before each run. Reviewed only this exact media and profile.

The EFI bystander booted independently. No preselection; only the two disks offered, no installer. Matched both full WWNs and capacities before and after rescan. Verified only the blank 68.7 GB target on its card and at final review. Planned a local account with root disabled and encrypted Btrfs `/` and `/home`, FAT EFI and ext4 `/boot`. Chose Reboot and confirmed loss of progress before commitment. Both disk identities, sizes and whole-file hashes matched. The bystander booted independently again. Discarded this guest before starting over.

## Fresh installation

At 10:21 UTC started with new disks and firmware. Verified the media and the matching cancellation record. The bystander booted alone. Again checked no NIC, no disk preselection, installer exclusion, both complete identities and sizes through rescan, then only the target on the selected card and final plan. The plan showed 629 MB EFI, 2.15 GB ext4 `/boot`, and encrypted Btrfs `/` and `/home` on one 65.9 GB partition. Used a disposable local user with root disabled. Rechecked media identity and cancellation immediately before committing at 10:27 UTC.

Storage configuration completed. Software installation reported **85 layers needed (8.2 GB)**. By 10:29 the WebUI reported installation failed with a critical error. The network message concerned error reporting. No diagnostic observer was present, so do **not** assign the previous run's errno, path or failing operation to this one.

Rebooted out of the installer. Both file sizes and identities matched, target bytes changed, the complete bystander hash matched and its independent read-only EFI boot passed again. Recorded failure, skipped target boots and discarded guest state and media. This does not supply a new login for #1104.

## What to isolate next

The release layers got smaller but the installer still failed. A different question is whether temporary files compete with the writable live root. For a direct SquashFS tree, [dracut 111 selects OverlayFS](https://github.com/dracut-ng/dracut-ng/blob/b3b4f7ef914b84964a56500cfec83f21dc513e6a/modules.d/70dmsquash-live/dmsquash-live-root.sh#L349-L357) and its [generator names a writable upper directory under `/run`](https://github.com/dracut-ng/dracut-ng/blob/b3b4f7ef914b84964a56500cfec83f21dc513e6a/modules.d/70dmsquash-live/dmsquash-generator.sh#L60-L68). This is source evidence, not an observed mount or free-space reading. Test a bounded, separate `/var/tmp` only in the live runtime, keeping the layered release and normal installer. Do not change the installed system, use the second disk as scratch, or count a declared mount as a successful deployment.
