# Private UEFI rehearsal (#1007)

This is a manual test helper, not an installer. Start with the [offline
review](../../docs/evidence/first-boot/media.md), [failed deployment](../../docs/evidence/first-boot/rehearsal.md)
and [same-media comparison](../../docs/evidence/first-boot/deployment.md).
Cancellation alone is not an installed session.
See the [First Boot checklist](../../docs/installer-anaconda.md#997-rehearsal)
for the evidence still owed by #997.

From the repository root, run the tests without QEMU, firmware or media:

```sh
python3 -B -m unittest discover -v -s tools/first-boot
```

## Private builder inputs (#1002)

The [runtime](runtime/Containerfile) is a separate Fedora 45 x86-64 Anaconda
environment, not the Alder OS or a development overlay. It is for the
[disposable builder](../../docs/installer-anaconda.md#private-iso-builder)
only. Never use the workstation's container store, keys or disks. No host
privileges are needed for the source tests above.

1. In a fresh builder, verify the [pinned inputs](../../docs/evidence/first-boot/builder-inputs.md)
   and pre-load `quay.io/fedora/fedora-bootc:45` locally. Only fetch upstream
   dependencies. The runtime context is just the three files in `runtime/`,
   **not** the repository or the payload source tree. Use `podman build
   --pull=never -t localhost/alder-runtime:probe` with that directory as
   the context. Check the RPM versions, one matching kernel and initramfs,
   live and Anaconda dracut modules, EFI files and Anaconda default target.
2. Separately build the verified source archive with `--pull=never --target
   release --build-arg ALDER_BUILD=private-8198625`. Name the result
   `localhost/alder:private-8198625` once in this fresh store. This local
   name must match [the defaults](runtime/interactive-defaults.ks) exactly.
   Do not substitute a tag for a digest check. Changing revision requires
   reviewing the source archive, recipe, name, defaults and tests together.
3. Disconnect the builder from the network. Check both manifest digests again.
   With both images in the builder's store, the tested Image Builder 92
   arguments are:

   ```text
   build --output-dir /output --output-name alder --with-manifest --with-buildlog
     --bootc-ref localhost/alder-runtime:probe
     --bootc-installer-payload-ref localhost/alder:private-8198625
     --bootc-default-fs ext4 generic-iso
   ```

   The filesystem flag is for the image build, not an instruction to partition
   an installation target. `ghcr.io/alderlinux/alder:testing` is only the
   installed system's future reference. Do not fetch or publish that tag.
4. Before attaching any result to a test guest, verify the embedded image
   against the release digest, inspect the actual boot entry and defaults,
   and compare ISO size and SHA-256 before and after transfer. Reject any
   unexplained discrepancy. In particular [check both manifest representations](../../docs/evidence/first-boot/media.md#two-manifest-representations)
   in a separate offline inspector. Never substitute a digest read from the
   medium for the original release digest. Keep artifacts private. Discard
   the builder and virtual storage even on failure. Follow the cancellation
   procedure below first.

The tests pin the entire source defaults and boot menu and check the declared
container inputs. They do not inspect a generated ISO, prove that Anaconda
uses those defaults, or establish offline operation. Record each untested
step as such; see [review #1033](https://github.com/alderlinux/alder/issues/1033).

## Diagnosing an offline deployment

In the **disposable inspector**, `embedded.inspect_store(store, expected)`
checks the same two manifests and parent chain as `verify`. Record
`largest_tar_bytes` privately alongside `local` and `config`. This is the
largest declared **uncompressed** layer, not the compressed descriptor, the
sum of all layers or proof that the tar can be reconstructed. [Skopeo's
storage reader](https://github.com/podman-container-tools/skopeo/blob/v1.25.1/vendor/go.podman.io/image/v5/storage/storage_src.go#L156-L236)
stages a whole uncompressed layer in a temporary file. Free space on the
installation target is not a measurement of live scratch space. Do not infer
a RAM minimum or a failure from the layer size alone. For the private
comparison, keep the ISO bytes and device layout fixed, repeat cancellation
at each guest memory size, and record the first observed difference. An
installer success screen is a separate result from booting the target alone.

For a **local installer VM**, keep `inst.noshell` and the NIC absent. Before
committing storage, try Ctrl+Alt+F1 and guest Alt+Tab to select
`packaging-log` by name, then Ctrl+Alt+F6 to return to WebUI. The [stock
console](https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/data/tmux.conf#L3-L29)
uses separate views. [Payloads](https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/modules/payloads/__main__.py#L20-L22)
logs the [bootc output](https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/modules/payloads/payload/rpm_ostree/installation.py#L797-L808);
[program.log does not](https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/core/util.py#L353-L375).
Observe during deployment, before reboot. Record only the operation and a
non-identifying error category. Never export the log or capture console
screenshots. If the view or decisive line is missing, leave the cause unknown.
`Bootc deploy complete` means the subprocess returned successfully, not that
later mounts, account setup, installation or boot succeeded.

## What was checked

**Runtime only, 14 December 2026.** The three source files here built in a
fresh Fedora 45 builder with the pinned base, restricted dependency access
and `--pull=never --layers=false`. The build checked the three Fedora EFI
files, required executables and both dracut modules. In the resulting
container with no network, checked the Anaconda default target, the single
bootc source/target line, locked root and absence of an `install` account.
The RPM query returned `anaconda-core-45.30-1.fc45`, `anaconda-webui-90-1.fc45`,
`dracut-live-111-5.fc45`, `firefox-162.0-1.fc45`, `gnome-kiosk-51.0-1.fc45`
and `bootc-1.17.1-1.fc45`. This does not establish that the UI starts or that
an account can be created. The runtime is not the release payload.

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

The stock helper allocates 6 GiB guest RAM plus overhead. **This is not a
validated install configuration**: the private KVM comparison failed at that
size. Do not treat the target disk’s capacity as installer scratch space. Before copying, the helper checks for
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
