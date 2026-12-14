# Private UEFI rehearsal (#1007)

This is a manual test helper, not an installer. **Synthetic tests only so far:**
no real QEMU launch, firmware, media, installation or Alder session verified here.
See the [First Boot checklist](../../docs/installer-anaconda.md#997-rehearsal-not-results)
for the evidence still owed by #997.

From the repository root, run the tests without QEMU, firmware or media:

```sh
python3 -B -m unittest discover -v -s tools/first-boot
```

## For a future private run

Assumes an ordinary non-root user on Linux with Python 3.11+, procfs, a local
Wayland desktop and a trusted `/usr/bin/qemu-system-x86_64` with GTK, q35,
TCG and virtio support. Requires the matching plain firmware files
`/usr/share/OVMF/OVMF_CODE_4M.fd` and `/usr/share/OVMF/OVMF_VARS_4M.fd`.
These paths, device options and guest compatibility are unverified. No fallback
to other firmware, remote display or hardware acceleration.

Allow 6 GiB guest RAM plus overhead and **80 GiB plus the ISO size and overhead**
free in `/var/tmp`. Each invocation uses a private temporary directory, a full
ISO copy and two sparse raw disks that can grow to their full sizes. Free space
is not reserved. Hashing reads 80 GiB twice, including holes; expect a pause
before the window opens and again after it closes. Emulation may be slow.

Use only a trusted, identified local non-dev `.iso` from #1002. The helper
checks regular-file type, sector alignment and the ISO 9660 `CD001` marker,
not authenticity, contents, bootability or filesystem locality. Verify the
candidate separately; don't change it during the run. Its name never enters
QEMU arguments. The private copy is a read-only raw CD-ROM. No host disk,
share, NIC, forwarding, monitor, extra arguments or credentials are supplied.
This assumes a trusted host and user; it is not a sandbox for hostile media.

```sh
python3 tools/first-boot/rehearse.py cancel ./candidate.iso
# Separately, only after reviewing the cancellation result:
python3 tools/first-boot/rehearse.py boot ./candidate.iso
```

In the local GTK window identify **ALDER-TARGET (64 GiB)** by size and serial,
not disk order. Leave **DO-NOT-SELECT (16 GiB)** unselected. Both disks are
writable so an unintended write can be detected. Stop if the presentation is
ambiguous, the medium is selectable, or review shows unexpected changes.

- `cancel`: cancel **in the guest before commitment**, then shut it down. Both
  disk hashes must match. Interrupting the helper is not this test.
- `boot`: starts from scratch. Only proceed manually on the target. Use no
  real secrets. Shut the guest down when finished; a guest reboot also ends
  the media VM. Only after a zero QEMU exit, unchanged bystander and changed
  target does the helper launch a second VM with just that target and a new
  copy of the original firmware variables. Observe boot, login and any further
  guest reboot offline, then shut down. Exit status does not prove installation
  or boot: closing a window can also return zero.

Record the printed before/after SHA-256 values by disk name and byte count
and the actual steps reached, with identifiers and secrets redacted. This
compares final logical contents, not writes later undone. The bystander has
only a marker, **no EFI partition or bootable OS**. Secure Boot, signing,
updates and rollback are not tested.

Treat errors, interruptions, space exhaustion or missing observations as
incomplete results. The helper removes its directory on normal exit and
handled failures, including Ctrl-C. Nothing is retained for retry; deletion
is not secure erasure. A crash or forced kill can leave a VM or directory
behind. Check that the VM is stopped and identify only your own abandoned
`/var/tmp/alder-rehearsal-*` directory before removing it. Never clean by glob.
