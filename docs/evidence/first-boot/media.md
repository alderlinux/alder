# Private media: build and independent inspection, 15 December 2026

[#1002](https://github.com/alderlinux/alder/issues/1002) · **Reached offline
review, not an installation result.** No publication, release signature,
Secure Boot qualification or hardware test. The ISO checksum, byte count,
private manifests and configuration ID are in the private run record.

## Separate images, one offline assembly

Used the [source archive and public OCI inputs](builder-inputs.md) as
recorded, including the digest-pinned Image Builder 92 container, not a
new resolution of `latest`. The build machine was a fresh disposable
Fedora 45 KVM guest: six vCPUs, 14 GiB RAM, 120 GiB virtual system disk,
read-only inputs and a separate empty 24 GiB virtual result disk. No host
storage or services shared with the guest. Only upstream dependency access
for the builds (Fedora and codec repositories, RPM Fusion, negativo17,
locked Rust dependencies and the Flathub descriptor). These are not a
frozen RPM repository snapshot or a reproducible-build claim.

- Built the [separate runtime](../../../tools/first-boot/runtime/Containerfile)
  from the three files at `b9201db625838f4717d0b040f1992cb614986f2e`.
  Checked hashes against the inputs and verified the package versions,
  default target and defaults described in the [recipe](../../../tools/first-boot/README.md).
- Built `--target release --build-arg ALDER_BUILD=private-8198625` from the
  pinned Alder tree, separately from the runtime. Both builds used
  `--pull=never --layers=false`. Verified the build stamp, bootc version,
  no `alder` user, no root authorized keys file, no `dnf` command and no
  installer defaults in this payload. Did not reuse the earlier disposable
  release-only control or assume its digest.
- Took the guest NIC down, checked for no default routes and rechecked both
  manifest digests. Ran the recipe's `generic-iso` command with `--network=none`
  on the builder container, local guest containers-storage and a guest-only
  output directory. Only this disposable guest ran privileged Image Builder.
  No registry push or pull of the future update reference.
- Checked the ISO header, sector alignment, size and SHA-256 in the guest;
  transferred only the ISO through the dedicated virtual result disk. Rechecked
  the exact byte range and SHA-256, kept a read-only file and discarded builder
  disks, seed and firmware variables.

## Read-only inspection, before the first installer boot

Booted a different Fedora 45 guest from its own system disk, with **no NIC**
and the candidate attached only as read-only data. Rechecked its size and
SHA-256 before attachment and again in the guest. Mounted ISO 9660 then
`LiveOS/squashfs.img` read-only inside the guest. Verified EFI `BOOTX64.EFI`,
the kernel and initramfs. The EFI and `boot/grub2` copies of `grub.cfg`
each contain one kernel line:

```text
linux /images/pxeboot/vmlinuz root=live:CDLABEL=Alder-Private rd.live.image quiet rhgb enforcing=0 inst.graphical inst.profile=fedora inst.noshell
```

The expanded live arguments include `enforcing=0` even though the live
configuration file says enforcing. This is **not** evidence of enforcing
SELinux in the installer. Check actual live and installed policies separately;
do not copy this argument to the installed system. No automated Kickstart,
remote UI or SSH option observed. The embedded interactive defaults matched
[the sole local source and future target line](../../../tools/first-boot/runtime/interactive-defaults.ks)
byte for byte. This does not prove Anaconda will use it.

### Two manifest representations

The first comparison **failed**: the bare `manifest` file did not hash to
the pre-assembly payload digest. The store has one image row, not two OS
images. It retains both the original digest-keyed manifest and a second
manifest for the local representation. Do not replace the expected digest
with the latter or trust the row's name alone.

In a fresh offline inspector, with the live root mounted read-only at
`/mnt/live`, used the [metadata check](../../../tools/first-boot/embedded.py)
with `expected` taken from the release build, **not** from the medium:

```python
from pathlib import Path
from embedded import verify

local, config = verify(Path('/mnt/live/var/lib/containers/storage'), expected)
```

- The original manifest bytes hashed to the expected release digest. The
  default manifest matched its own digest-keyed copy. The only change was
  the final layer descriptor: gzip to uncompressed tar, including digest
  and byte count. The store records the tar size and digest even in its
  compressed fields for that layer. It does not supply the original gzip
  blob for an independent rehash.
- Both manifests identified the same configuration. Hashed its bytes and
  checked its size and image ID. Matched all 67 ordered uncompressed layer
  identities against the configuration and followed the storage parent
  chain, checking recorded identities and sizes through the base.
- Discarded inspector storage after each attempt. Any exception, missing
  blob, changed source digest or unexplained difference stops rehearsal.

This checks **metadata**, not the contents of extracted overlay directories,
the security of an untrusted filesystem or the digest bootc will report.
Use the helper only inside the disposable inspector on this known layout.

## Interactive cancellation, separate guest

Ran the [rehearsal helper](../../../tools/first-boot/rehearse.py) in `cancel`
mode on Ubuntu under WSL2. Used a private headless Sway display, QEMU 10.2.1
(q35, TCG, 4 vCPUs, 6 GiB RAM), plain OVMF 2025.11 with fresh variables,
no NIC and no shares. Checked the private copy against the recorded ISO
SHA-256 before booting it as a read-only DVD. The only writable disks were
the helper's fresh sparse regular files, 64 GiB and 16 GiB. The smaller
one had a synthetic marker, not an EFI partition or bootable system.

1. The local Anaconda WebUI started. It said **Fedora Linux 45**, with a
   pre-release badge, not Alder. Early boot reported a missing `.buildstamp`.
   The network step showed no networks and no interface. **Next** became
   available without a connection. Left date and time at their defaults.
2. No disk was selected initially. The destination picker showed exactly two
   Virtio devices, `vda` (68.7 GB) and `vdb` (17.2 GB), not the DVD. Only the
   different sizes distinguished the intended disk reliably here: the serials
   were not shown. Selected only `vda`. See [#1043](https://github.com/alderlinux/alder/issues/1043)
   for product identity and equal-size disk review.
3. Selected encryption, supplied disposable test values and planned a standard
   local account with admin access. Left the root account disabled. **Review
   and install** listed only `vda`: a 629 MB ESP, 2.15 GB ext4 `/boot` and
   two encrypted Btrfs subvolumes on the same 65.9 GB partition, labelled
   `/` and `/home`. This does not establish LUKS2, compression or the actual
   `/var/home` layout ([#253](https://github.com/alderlinux/alder/issues/253)).
4. Chose **Reboot**, not **Erase data and install**, then confirmed the
   warning that progress would not be saved. With `-no-reboot`, QEMU exited
   zero. Rechecked both files: same inodes, lengths and full SHA-256 hashes
   as before launch. Discarded the test disks, firmware variables and ISO
   copy. This establishes unchanged final contents, not that no writes ever
   occurred.

The [remaining rehearsal](../../installer-anaconda.md#997-rehearsal-not-results)
needs an actual offline deployment, independent target boot, account login,
a bootable EFI bystander and installed-system checks. Network-page navigation
says nothing about bootc target reachability or installation completion.
