# Private UEFI rehearsal (#1007)

This is a manual test helper, not an installer. **No Alder media, installation
or installed session has been tested here.**
See the [First Boot checklist](../../docs/installer-anaconda.md#997-rehearsal-not-results)
for the evidence still owed by #997.

From the repository root, run the tests without QEMU, firmware or media:

```sh
python3 -B -m unittest discover -v -s tools/first-boot
```

## What was checked

On 2026-12-14, a separate smoke test called `launch()` twice on Ubuntu under
WSL2, with QEMU 10.2.1, OVMF 2025.11 and an isolated headless Sway display.
It used 32 MiB blank regular files instead of an ISO and full-sized disks.
The first VM reached TianoCore and attempted the DVD; both disk hashes were
unchanged. With the DVD and bystander removed and fresh variables, the second
VM attempted the remaining disk. Both reported no bootable device, as expected,
and exited zero on window close. This checks the two device configurations,
not the CLI's ISO checks, cancellation, installer or a successful boot.

## For a future private run

Assumes an ordinary non-root user on Linux with Python 3.11+, procfs, a local
Wayland desktop and a trusted `/usr/bin/qemu-system-x86_64` with GTK, q35,
TCG and virtio support. Requires the matching plain firmware files
`/usr/share/OVMF/OVMF_CODE_4M.fd` and `/usr/share/OVMF/OVMF_VARS_4M.fd`.
Compatibility with the actual installer and guest is unverified. No fallback
to other firmware, remote display or hardware acceleration.

Allow 6 GiB guest RAM plus overhead. Before copying, the helper checks for
**84 GiB plus the ISO size** free in `/var/tmp`: 80 GiB for both sparse disks
at full size and 4 GiB of headroom. This does not reserve space; other writes
can still exhaust it. The private copy is limited to the original ISO size.
Hashing reads that copy once and 80 GiB of disks twice, including holes;
expect a pause before the window opens and again after it closes. Emulation
may be slow.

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

Record the printed SHA-256 of the private `media.iso` copy, the before/after
hashes by disk name and byte count, and the actual steps reached, with
identifiers and secrets redacted. The disk hashes compare final logical
contents, not writes later undone. The bystander has only a marker, **no EFI
partition or bootable OS**. Secure Boot, signing, updates and rollback are
not tested.

Treat errors, interruptions, space exhaustion or missing observations as
incomplete results. The helper removes its directory on normal exit and
handled failures, including Ctrl-C. On SIGINT, SIGTERM or SIGHUP during VM
startup or execution, it waits for startup to return, kills any running VM
and reaps it before cleanup. Nothing is retained for retry; deletion is not
secure erasure. A crash or forced kill can leave a VM or directory
behind. Check that the VM is stopped and identify only your own abandoned
`/var/tmp/alder-rehearsal-*` directory before removing it. Never clean by glob.
