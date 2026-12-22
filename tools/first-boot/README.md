# Private UEFI rehearsal (#1007)

This is a manual test helper, not an installer. Start with the [offline
review](../../docs/evidence/first-boot/media.md), [failed deployment](../../docs/evidence/first-boot/rehearsal.md)
and [same-media comparison](../../docs/evidence/first-boot/deployment.md).
The [6 GiB retest](../../docs/evidence/first-boot/scratch.md) reached two
cold logins with separate release layers and live scratch space.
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
   dependencies. The runtime context is just `Containerfile`, `iso.yaml`,
   `interactive-defaults.ks` and `var-tmp.mount` from `runtime/`, **not**
   the repository or the payload source tree. Use `podman build
   --pull=never --layers=false -t localhost/alder-runtime:probe` with that directory as
   the context. Check the RPM versions, one matching kernel and initramfs,
   live and Anaconda dracut modules, EFI files and Anaconda default target.
   Require the exact [live-only scratch mount](runtime/var-tmp.mount) as
   `/usr/lib/systemd/system/var-tmp.mount` (root-owned 0644), required by
   `local-fs.target` through the relative link in `local-fs.target.requires`.
   Run [`check-runtime-identity.sh`](check-runtime-identity.sh) on the built image: the
   live root and the initramfs say Alder Linux, and no Fedora release or logo package is
   installed (#1194), and the WebUI success screen's link and QR code point at
   Alder's issue tracker, not Fedora's forum (#1271).
   Run [`check-runtime-fonts.sh`](check-runtime-fonts.sh) too: the language list on the
   Welcome page needs a font for each script it shows (Arabic so far, #1279).
   Reject a symlink at `/var/tmp`, hidden content there, a shadowing unit
   or overrides. Repeat the unit and link checks in the independent ISO
   inspector. Keep this unit and enablement out of the release payload.
2. Separately build the **release payload** from the verified source archive.
   Keep the existing Containerfile steps as separate layers. Do **not** carry
   the runtime's `--layers=false` over to this build: combining the package
   transactions produced a layer over 5 GiB in the [failed 6 GiB rehearsal](../../docs/evidence/first-boot/deployment.md#deployment-space-error--december-19).
   The [layered comparison](../../docs/evidence/first-boot/layers.md)
   reduced that peak but **did not fix installation on its own**. These are
   the payload arguments for reproducing it inside the disposable builder;
   retain the reviewed dependency-only network and hostname controls:

   ```text
   --pull=never --layers=true --no-cache --iidfile /run/payload.iid
   --target release --build-arg ALDER_BUILD=private-8198625
   -f image/Containerfile -t localhost/alder:private-8198625 .
   ```

   Use the local name only once. It must match [the defaults](runtime/interactive-defaults.ks) exactly.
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
   medium for the original release digest. Compare the configuration ID and
   ordered diff IDs with the builder's records and measure the largest tar
   again. A change in packaging can reintroduce a large layer even with
   `--layers=true`. The inspector accepts Fedora 45's empty vendor additional
   store and nothing else ([Which store is checked](#which-store-is-checked), #1247). Keep artifacts private. Discard
   the builder and virtual storage even on failure. Follow the cancellation
   procedure below first.

The tests pin the entire source defaults and boot menu and check the declared
container inputs. They do not inspect a generated ISO, prove that Anaconda
uses those defaults, or establish offline operation. Record each untested
step as such; see [review #1033](https://github.com/alderlinux/alder/issues/1033).

### Which store is checked

`verify` and `inspect_store` take the **root of the read-only live filesystem**,
never a store path. They merge that root's `storage.conf` files as
[containers/storage v1.25.1](https://github.com/podman-container-tools/skopeo/blob/v1.25.1/vendor/go.podman.io/storage/pkg/configfile/path.go)
does for uid 0 (first of `/etc/containers` and `/usr/share/containers`, then every
`storage.rootful.conf.d` and `storage.conf.d` entry by name, `/etc` over `/usr/share`)
and take `graphroot` from the result. They fail unless the driver is `overlay`
and no `imagestore`, `additionalimagestores` (one exception, below), `additionallayerstores`,
`transient_store`, root user configuration, `volatile-layers.json`, `$` in the graph root, case-variant
spelling, symlink on any path read, or mention of `CONTAINERS_STORAGE_CONF`,
`STORAGE_OPTS` or `STORAGE_DRIVER` under `/etc` or `/usr/lib/systemd` is found.
Duplicate or case-variant keys in `images.json`, `layers.json` and the verified
blobs are refused, because Go would merge them, and a layer record's
`compressed-diff-digest` must be absent or its own diff ID, because the reader
looks layers up by digest.

The one additional store accepted is the Fedora 45 default, observed on the real
medium ([ISO 1 gate](../../docs/evidence/first-boot/iso1-gate.md), #1247): the
rootful vendor drop-in `/usr/share/containers/storage.rootful.conf.d/00-vendor-rootful.conf`
sets `additionalimagestores = ["/usr/lib/containers/storage"]`, and that directory holds
only `images.lock` and `layers.lock`. The list must be exactly that one path, the
directory must exist in the inspected root with no symlink on the way, and it must
hold nothing but those two regular files (no `*.json`, no `overlay-*`); it must not be
the graph root. Anything else, including a missing directory, is refused. A
non-empty or different additional store, and any `additionallayerstores`, still fail.

Not covered: the environment of the running installer process, a store
mounted over `graphroot` at boot, and a read against the real library. If the
inspection rejects a real medium, record the rejected setting rather than loosening
the check.

## Diagnosing an offline deployment

In the **disposable inspector**, `embedded.inspect_store(root, expected)`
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
committing storage, check which views are available. On December 18 the
6 GiB guest listed `packaging-log` as window 6 but could not select it.
The [stock console](https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/data/tmux.conf#L3-L29)
creates that view, but the [restricted service](https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/data/systemd/anaconda-noshell.service)
removes the usual bindings and binds only 1–5 for selection. Do not work
around that restriction. We stopped before changing storage. Both disk
hashes matched and the bystander still booted independently. The private
installation wrapper expected a changed target and failed its assertion;
this observation is **not** a new cancellation receipt or installation. [Payloads](https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/modules/payloads/__main__.py#L20-L22)
logs the [bootc output](https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/modules/payloads/payload/rpm_ostree/installation.py#L797-L808);
[program.log does not](https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/core/util.py#L353-L375).
Never export logs or capture console screenshots. Without a decisive
observation the cause remains unknown.

### Separate test-only observer (#1065)

[Source](diagnostic/observer.py), synthetic tests, an [unbooted inspection
control](#inspection-control-19-december-2026), a [pre-commit WebUI
check](#pre-commit-webui-check-19-december-2026) and a [live diagnostic
failure](../../docs/evidence/first-boot/deployment.md#deployment-space-error--december-19).
Require separate review before using this recipe. Do not
change the normal runtime, installed image, boot arguments, existing tmux
bindings, SELinux or trust policy. Keep all builder and guest restrictions
above. No shell, service forwarding, input device, shared storage or log
transport. Stock Anaconda may itself keep logs on the disposable target.

1. In a fresh **offline disposable builder** verify the original runtime and
   release manifest identities independently of their tags. Use only the
   three tracked files under `diagnostic/` as a separate build context with
   `--pull=never --network=none --layers=false`. Give the derivative a fresh
   private name and record its identity. Inspect its [whole filesystem and
   execution configuration](#comparing-the-live-images): just the Python
   file, [service](diagnostic/alder-private-observer.service) and wants link.
   Use it only for `--bootc-ref`, **never** for the installer payload. Repeat
   the independent inspection above. Check the two live command-line flags
   `rd.live.image` and `inst.noshell`, service isolation, dedicated output VT
   and absence of all observer files from the release. Stop on disagreement.
2. Repeat cancellation on these exact bytes and profile. On the new disks,
   too, require `OBSERVER_STARTED`, `LOG_OPEN` and `MODULE_INIT` on the
   dedicated output-only VT8 **before** commitment. Return to the WebUI and
   review the entire plan. A missing, contested or inaccessible VT, skipped
   unit, missing marker, timeout or unsafe source is a stop, not a reason to
   relax the controls. The observer reads a pinned, private root-owned log
   using the [Payloads logging format](https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/modules/common/__init__.py#L45-L66).
3. Record only the stage and fixed labels. `DEPLOY_STARTED` precedes setup;
   `COMMAND_STAGE` precedes invocation; `OUTPUT` identifies a framed bootc
   line. Labels appear once, not once per error. A path and `NO_SPACE` on
   **different** records need not be related. Even the same-line label or a
   low free-byte sample on live `/var/tmp` after the command marker does not
   identify the backing filesystem, exhausted resource or cause. `DEPLOY_RETURNED`
   means the subprocess returned successfully, not that later installation
   or boot succeeded. Never infer success from silence or an old VT screen.
   Unknown formats, file changes (including undetected rapid truncate/refill),
   partial lines, any limit, termination or missing output are inconclusive.
4. Run all disk-preservation and independent boot checks even on failure.
   Discard the diagnostic media and synthetic state. Confirm any remedy with
   a new inspected **uninstrumented** candidate, starting with cancellation.

### Comparing the live images

Do this **inside the offline disposable builder**, before assembly. A
successful build or one extra layer alone is not a file comparison. Reconcile
stock, derivative and payload IDs from separate `--iidfile` outputs with the
corresponding `podman image inspect` records and independently recorded
manifest digests. Check the build contexts against the reviewed sources, not
just local tags. No observer paths may occur in the release payload.

Use [runtime_delta.py](runtime_delta.py) outside the three-file derivative
context. With containers stopped, mount only the two trusted images via
`podman image mount` in that guest. No binds, nested mounts or concurrent
writers. In a private builder script:

```python
# stock_info and diagnostic_info are the individual Podman inspect records.
# All three paths are absolute pathlib.Paths inside the disposable builder.
import runtime_delta

runtime_delta.check_images(stock_info, diagnostic_info)
compared, directory_times = runtime_delta.compare(stock_root, diagnostic_root, context)
```

The comparison checks inherited path types, owners, modes, device IDs,
extended attributes, non-directory link counts and hardlink groups, link
text and regular-file bytes. It permits modification-time changes only on
ancestor directories of additions. A new wants directory may contain only
the expected relative link. The two new regular files must be root-owned
0644 and match the reviewed context. This compares visible files, **not**
raw layer encodings, inode numbers, access times, creation times or image
history. It cannot authenticate the inputs. Unmount the views on exit.
Stop on any exception or unexplained difference; never print a raw exception
or private image record into public evidence.

### Inspection control, 19 December 2026

Built the [pinned release source](../../docs/evidence/first-boot/builder-inputs.md)
at `8198625`, stock runtime at `0d10aa8` and the separate observer context at
`d7dd2e8`. The dependency stage needed HTTPS access to the Fedora 45 updates
archive for headers matching the pinned kernel. The release build retained
the kernel-module stages. Disabled the guest route before building the
observer derivative and assembling the **4,466,044,928-byte** private ISO.
No signing or release claim.

The first no-NIC inspection stopped on a malformed expected digest: the
private template had prepended `sha256:` to an already qualified value.
Corrected the template, not the source of the expectation. A fresh inspector
on the same read-only bytes checked both boot entries, exact observer files
and link, defaults, original and local manifests, configuration and the
67-layer chain. Layer 66 was the largest declared uncompressed layer at
5,321 MiB rounded down. This is not a live free-space measurement.

That build checked one extra layer and the intended files, **not** the full
comparison above. Discarded the control without booting it. No cancellation,
installation or diagnosis follows. The comparison helper is tested on
synthetic directories and inspect records; no run of it on a real installer
is claimed here.

### Pre-commit WebUI check, 19 December 2026

A **different** private diagnostic ISO measured 4,466,049,024 bytes. Before
assembly, an earlier private version of the comparison checked the three
build IDs against inspection records, the execution configuration and the
mounted stock and diagnostic images. It compared 161,365 inherited paths,
with three permitted ancestor directory time changes. Checked the new files
and relative service link and their absence from the release. This was not
an execution of the later tracked Python helper. The release, stock runtime
and observer source revisions were the same as for the preceding control.

Reconciled the source archive, upstream image descriptors and reviewed
contexts with the builder inputs. A separate no-NIC inspector verified the
read-only ISO, both boot entries, observer and defaults, original and local
manifests, configuration and 67-layer chain. The largest declared layer was
again 5,321 MiB. Rechecked the private copy before any rehearsal guest.

A private adaptation of the [fixed SCSI pair](drives.py) used KVM, four
vCPUs, **6 GiB** (not the CLI's `--kvm` memory setting), fresh plain OVMF,
no NIC and no host shares. The Fedora Linux 45 WebUI showed no networks and
no destination selected. The picker offered only two unchecked disks of the
same model, not the DVD. Matched **both full WWNs** and capacities before
and after rescan. Selected only the 68.7 GB blank disk, not the 17.2 GB EFI
bystander. Rechecked the full target WWN on its card and at final review.
The plan named only that disk: 629 MB EFI, 2.15 GB ext4 `/boot`, encrypted
Btrfs `/` and `/home` on the same third partition. Used disposable local
account and encryption values. Chose Reboot and confirmed loss of progress
**before erasing anything**. Both whole-file hashes, sizes and identities
matched. The bystander booted independently read-only before and after.

The headless display did not provide a live operator view of VT8. No
console screenshots were taken. **Readiness unknown on that run**, not
evidence that the service failed. Stopped at the operator prompt without
issuing a cancellation receipt. No deployment or cold boot followed from
that check.

A [new live run](../../docs/evidence/first-boot/deployment.md#deployment-space-error--december-19)
repeated cancellation and used fresh disks for installation. An operator
confirmed the three readiness labels both times. Software installation
failed with a no-space indication and a `/var/tmp/` path on the same
bootc output line. The bystander remained intact and independently
bootable. No installation success or minimum memory requirement inferred.

## What was checked

**Runtime only, 14 December 2026.** The original three files built in a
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

## Verified two-disk rehearsal (#1103)

Assumes an ordinary non-root user on Linux with Python 3.11+, procfs, a local
Wayland desktop and a trusted `/usr/bin/qemu-system-x86_64` with GTK, q35,
TCG and virtio support. Requires the matching plain firmware files
`/usr/share/OVMF/OVMF_CODE_4M.fd` and `/usr/share/OVMF/OVMF_VARS_4M.fd`.
For the synthetic bystander install `sgdisk`, `grub-mkimage` with x86-64 EFI
modules and mtools on the test host (Ubuntu: gdisk, grub-common,
grub-efi-amd64-bin, mtools). No loop devices or host mounts.

Choose one profile for cancellation, installation and both target boots.
All use four vCPUs. Budget host overhead in addition to the guest RAM.

| Option | Accelerator / CPU | Guest RAM |
| --- | --- | ---: |
| Neither (default) | TCG / max | 6 GiB |
| `--kvm-6g` | KVM / host | 6 GiB |
| `--kvm` | KVM / host | 32 GiB |

Use KVM only with reviewed access. No fallback. The 6 GiB KVM profile
reproduces the [deployment comparison](../../docs/evidence/first-boot/layers.md)
without a private memory override. The [successful retest](../../docs/evidence/first-boot/scratch.md)
is **not** a RAM minimum or a TCG result. Independent EFI checks always
use TCG. Do not treat the target disk’s
capacity as installer scratch space. Before copying, the helper checks for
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

Start in a **new empty directory outside the checkout**, mode 0700, one
operator and one candidate/configuration per directory. Set `umask 077`.
Put the independently recorded ISO byte count and lowercase SHA-256 in
`expected.iso.txt` (mode 0600): one decimal integer, one ASCII space, 64 hex
digits, one LF. Copy from the trusted assembly/inspection record, **not** a
hash of the file you are about to test. No links. The helper compares the
actual private copy before launching **any** VM. The expected file and the
review receipt contain private identifiers. Never upload or commit them.

```sh
# Point helper at this checkout's tools/first-boot/rehearse.py.
python3 -B "$helper" cancel "$iso" --kvm --scsi
# Separately, after review, from the same private directory:
python3 -B "$helper" boot "$iso" --kvm --scsi
```

For the lower-memory KVM comparison replace `--kvm` with `--kvm-6g` in
**both** commands. For TCG omit both flags. Changing profiles requires a
new private directory and cancellation even when RAM or accelerator matches.
Answer the operator prompts
from a terminal. Type `FAIL` for an observed failure; stop or give no answer
for an unknown result. Closing the VM or receiving exit zero proves nothing.

Read the two identifiers the helper prints **before** entering the GTK
window. Check that there is no preselection, only the two expected disks
are offered, and the installation DVD is not a destination. Both disks are
writable to detect an unintended change. Identify the **64 GiB** blank target
by its capacity and the complete identifier on screen. Leave the **16 GiB**
bystander unselected. Repeat the match after rescan, on the selected card
and at final review; inspect the entire target-only plan. Do not infer disk
identity from order, model, a suffix or a guest name such as `sda`.

- `--scsi` uses Virtio SCSI with distinct synthetic world wide names (WWNs)
  and identical model descriptions. Match the **full target WWN**. The
  bystander has the lower address. The disks keep their identities on
  independent boots. This is a controlled test configuration, not a fix for
  missing identifiers in the picker.
- Without `--scsi` both devices use Virtio block. Match the **full serial**.
  The [equal-size control](../../docs/evidence/first-boot/identity.md)
  found **no visible block serial** in WebUI 90. A host-side serial alone
  does not pass this check. That separate control used two 64 GiB disks.

If a check cannot be completed, reboot without committing and answer `FAIL`;
do not issue or reuse a receipt. Use the same flags for both commands.
The v2 receipt binds the media, CPU/RAM profile, disk capacities, controller
and device identities. Earlier receipts are not accepted. For any change,
use a fresh private directory and repeat inspection and cancellation.

- `cancel`: cancel **in the guest before commitment**, then shut it down. Both
  disk hashes must match. Only confirm `CANCELLED` after checking the
  target-only plan and actually cancelling. Creates `reviewed.cancel` once;
  a local record of review, not a signature or protection against a dishonest
  operator. Interrupting the helper is not this test.
- `boot`: requires the matching size, digest, VM profile and reviewed
  cancellation. Starts from scratch. Only proceed manually on the target.
  Use synthetic credentials, encryption and an ordinary local account.
  Shut the guest down when finished; a reboot also ends the media VM. Only
  confirm `INSTALLED` if you saw success. With a changed target, intact
  bystander and clean exit the helper starts the target **alone twice**,
  each time with fresh firmware variables. Unlock, select Alder, sign in,
  inspect the installed state, log out and power off. Confirm `SIGNED-IN`
  separately for each observed sign-in and shutdown. Keep the original
  home marker for the second check. No saved VM state or injected commands.
  Input typed before a question appears is discarded, and the answer is
  read from the terminal only after the question; with no terminal, or if
  the discard fails, the run is `INCOMPLETE`.

The bystander has a GPT, FAT32 ESP with a GRUB marker and separate FAT32
file data. Before and after the media run it must boot **by itself**,
read-only, with fresh firmware. Only this synthetic guest has serial output,
to a private temporary marker file. A failed installation still needs the
post-checks. After a media timeout or a deferred interrupt the helper reaps
the guest, reports both disk comparisons and checks the bystander boot. Let
those checks finish. Neither unchanged bytes nor an intact bystander turns
an interruption into a cancellation or successful install. If the machine
stops, the helper is killed, a disk is replaced or a check cannot finish,
record missing observations as unknown. Start over with fresh storage;
do not resume an interrupted guest. Record only redacted results. Disk hashes
compare final logical contents, not writes later undone. Secure Boot,
signing, updates and rollback are not tested.

**KVM 6 GiB calibration, 20 December 2026.** Checked the new profile's
machine, CPU, RAM and disabled interfaces, then used just that argument
prefix with `-S -display none`. The paused, diskless guest hit the
three-second deadline and was reaped. Compared the two existing profiles
on both controllers with the previous receipt implementation; all four
matched, none accepted the new profile. Synthetic tests check the full
media and two isolated target commands. Not an installer or boot result.

**SCSI calibration, 19 December 2026.** With the same relocated EFI tools
as below, two independent read-only SCSI boots of a newly prepared 16 GiB
bystander passed with identical whole-file hashes. A one-byte change in its
data partition changed the hash but not the third successful boot. Discarded
the disks and firmware. This tests the independent bystander path only; it
is not an installer run, target boot or cancellation receipt.

**Calibration, 18 December 2026.** With the GRUB and mtools binaries and
modules relocated to private paths, exercised `prepare` and `verify` on
real disposable files under QEMU 10.2.1/TCG and plain OVMF 2025.11. Two
independent EFI boots preserved the whole 16 GiB hash. Changing one byte
in the data partition changed that hash but still passed a third EFI boot.
The CLI rejected a mismatched synthetic ISO and a missing review receipt.
A paused TCG guest with no disks hit a two-second `run_vm` deadline and was
reaped, leaving no children. Discarded scratch. The [installed run](../../docs/evidence/first-boot/deployment.md)
used a private adaptation, **not** this revised CLI. The unit tests use
synthetic files and mocked subprocesses, not an actual installer.

Limits: 30 minutes per ISO copy or disk hash pass, 60 seconds per disk
preparation command, 90 seconds per independent EFI boot, 90 minutes per
interactive VM and five minutes per operator answer. Use a responsive local
filesystem; these are not hard bounds on kernel stalls. Treat interrupted,
out-of-space or missing observations as incomplete, not a pass. The helper removes its directory on normal exit and
handled failures, including Ctrl-C. On SIGINT, SIGTERM or SIGHUP during VM
startup or execution, it waits for startup to return, kills any running VM
and reaps it before cleanup. No guest disk is retained for retry. Remove
your own private records after the rehearsal; deletion is not secure erasure. A crash or forced kill can leave a VM or directory
behind. Check that the VM is stopped and identify only your own abandoned
`/var/tmp/alder-rehearsal-*` directory before removing it. Never clean by glob.
