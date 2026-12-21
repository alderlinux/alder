# An offline Anaconda installer for First Boot

**#999, 14 December 2026 · source review only.** For the [private media prototype](https://github.com/alderlinux/alder/issues/1002) and [installation rehearsal](https://github.com/alderlinux/alder/issues/997), try **Image Builder `generic-iso` + local Anaconda WebUI + an embedded Alder bootc image** first. Upstream documents the parts, not a successful offline Alder install. The original research did not boot a VM. The later builder probe below is not an installation test. This is a private prototype recommendation, not a release decision or a new front end (#212).

## What the evidence covers

- [Alder's recipe](../image/Containerfile) targets Fedora 45. The [base probe](landscape.md#fedora-atomic-and-bootc) found bootc 1.17.1. Sources below: Anaconda `fedora-45` (45.30), upstream WebUI 94 and Image Builder v92.0.0, **not** a verified set of Fedora RPMs.
- [Fedora 45 WebUI notes][atomic] put Atomic desktops on WebUI, not every Fedora ISO. The separate remote browser mode is a technology preview. [Anaconda selects WebUI][select] in graphical mode when installed, otherwise GTK; `inst.graphical` alone does not force GTK. Use the [local browser launcher][local], not `inst.webui.remote`, RDP or a second machine.
- [Anaconda's bootc support][ks] dates to Fedora 44. The [WebUI source picker][picker] is for DNF, not a bootc image chooser. Supply the payload in the media defaults. WebUI has [disk selection, encryption, account creation and review][steps], but the [KDE profile][kde] hides accounts in **both** interfaces. Start with the [base Fedora profile][profile] and require an ordinary account in the installer, not a first-login wizard.
- **Offline is the deciding test.** Even for local images, [45.30's bootc source][source] reports network required and estimates just 500 MB. [WebUI's network page][network] checks for an active checkpoint or dialog, not connectivity; [GTK's network spoke][gtk-network] can be mandatory and incomplete offline. Neither the presence of the screens nor the space estimate proves the install will finish.

## Private ISO builder

**Owner decision, 14 December 2026 ([#1011](https://github.com/alderlinux/alder/issues/1011)).** For #1002 the owner approved a fresh, disposable Fedora VM. Confine all build privileges, including loop devices and mounts, to that VM. Use only throwaway virtual storage and allow network access only to fetch upstream dependencies. No host shares, physical disks, personal container stores, secrets or forwarding of host services. This is a trust boundary, not a build or test result.

- [ ] Pin and record the builder versions and Alder input commit. Build the `release` target, not `base` or a development overlay. CI drill logs are not a payload or ISO.
- [ ] Record the payload and runtime digests, ISO checksum and measured size privately. A local working name is not a release tag. Do not upload, publish, promote or release the candidate.
- [ ] Verify the checksum before attaching the ISO read-only to separate installer VMs with no NIC (#997, [#1007](https://github.com/alderlinux/alder/issues/1007)). No automatic partitioning or wiping. First cancel at review and verify unchanged disk hashes before any install.
- [ ] On success or failure, destroy the builder and its storage. Discard the private ISO and test VMs with their disks after rehearsal. Keep only redacted evidence.

**Builder preflight, 14 December 2026.** Verified the Fedora 45 signature on the [Cloud checksum](https://dl.fedoraproject.org/pub/fedora/linux/releases/45/Cloud/x86_64/images/Fedora-Cloud-45-1.4-x86_64-CHECKSUM) with [Fedora’s key](https://fedoraproject.org/fedora.gpg) (`4F50 A611 4CD5 C697 6A7F 1179 655A 4B02 F577 861E`). `Fedora-Cloud-Base-Generic-45-1.4.x86_64.qcow2` matched SHA-256 `50bdc5e70f6a24f540932d15411c1c6ae9fcfa40fb990d876d83c5cc823b2ad0`.

Booted the unmodified base through a fresh 120 GiB qcow2 overlay on QEMU 10.2.1/KVM and plain OVMF with fresh variables. The only other guest drive was a read-only NoCloud seed. No NIC or host shares. Guest checks found only loopback, Fedora 45, kernel `7.2.11-300.fc45`, Podman `6.1.3-1.fc45`, and neither `osbuild` nor `image-builder`. A guest-only tmpfs mount and unmount succeeded. Shut down and discarded the overlay, seed disk and variables. This verifies the VM boundary and basic guest privileges, not loop-device assembly, a release payload, ISO or installed session. The checklist belongs to each #1002 run.

**Separate #1002 input check.** The [source archive and OCI input notes](evidence/first-boot/builder-inputs.md) record the guest loop test, Image Builder version, imported Fedora base and a failed build without dependency access. This is not an offline installation result.

**Private assembly, 15 December 2026.** The [media inspection and cancellation drill](evidence/first-boot/media.md) records the non-dev payload build, offline assembly, generated kernel arguments and two manifest representations. In a separate no-NIC VM, WebUI reached target review and cancellation left both full disk hashes unchanged. The original release manifest was retained alongside a local tar representation. Check both separately. These checks do not establish what Anaconda deploys.

## Minimal prototype

1. **Builder.** Follow the [migration guide][migration], not the old `bootc-image-builder --type iso` command. Use `image-builder build` with `generic-iso` (`bootc-generic-iso` is [an alias][alias]). `--bootc-ref` names the **installer runtime**, not the OS to deploy. A bootable live filesystem alone is not an installer.
2. **Runtime.** The [private Fedora 45 x86-64 recipe](../tools/first-boot/runtime/Containerfile) adapts the [Rawhide WebUI example][example] to a separate container with [Anaconda image dependencies][deps], WebUI, Cockpit, Firefox and GNOME Kiosk, Anaconda startup, matching kernel/live initramfs and Fedora shim/GRUB EFI files. [Fedora 45 lists WebUI 90](https://packages.fedoraproject.org/pkgs/anaconda-webui/anaconda-webui/fedora-45.html), whose [launcher calls Firefox](https://github.com/rhinstaller/anaconda-webui/blob/90/webui-desktop#L105-L158); upstream 94 uses [an opener][opener]. Record actual RPM versions. Do not copy the example’s registry source, password removal or extra UID 0 account. Check local startup with the Fedora profile and no installer shell, remote UI or SSH.
3. **Payload.** Preload the non-dev Alder image by verified digest into the builder's store. Give it a unique name `P` and pass `--bootc-installer-payload-ref P` to [embed it][offline]. In the runtime's `/usr/share/anaconda/interactive-defaults.ks`, supply only the source and update reference (schematic):

   ```text
   bootc --source-imgref=containers-storage:P --target-imgref=T
   ```

   `P` must resolve inside the ISO to that payload. The [private defaults](../tools/first-boot/runtime/interactive-defaults.ks) use `localhost/alder:private-8198625` in a clean guest store, **not** a local registry. On 14 December 2026 the owner approved `ghcr.io/alderlinux/alder:testing` as `T` for this disposable rehearsal only, [without a transport prefix][refs]. Do not pull from or push to it for installation. Verify the embedded digest independently of the installed reference ([review #1033](https://github.com/alderlinux/alder/issues/1033)). The target is neither the ISO nor the local store. It does not establish a permanent channel or prove reachability: bootc 1.17.1 [conditionally checks the target][fetch]. [Interactive defaults][defaults] are [deprecated][deprecated]; recheck on upgrade. Do not substitute an automated Kickstart that can [proceed without confirmation][auto].
4. **Target.** Anaconda plans storage, including the [EFI system partition][esp]. It [passes LUKS arguments and both references to bootc][deploy] for filesystem deployment and GRUB setup. Test one selected disk only: upstream cautions against spanning disks and arbitrary mount points. Do not infer the installed layout from the ISO's filesystem.

**Fallback.** For a WebUI-only failure, try a separate `anaconda-gui` runtime without WebUI, retaining the same defaults and checks ([GTK storage][storage], [user][user]). If offline deployment itself fails, stop and isolate it upstream.

**Why not Titanoboa first?** [Bluefin's workflow][bluefin] pins [Titanoboa][titan] to assemble live media. Its [non-LTS Anaconda hook][hook] hides accounts, uses `ostreecontainer` from local storage with signature verification disabled, then switches to a registry in `%post`. Image Builder's native `bootc` example avoids that extra switch. Don't copy Bluefin's trust settings.

## Built in CI, from a signed digest (#1241)

For the public pre-alpha ISO (#158) the media is built by [`iso.yml`](../.github/workflows/iso.yml) on `main`, not on a workstation. It starts after `publish image` succeeded (or by hand: `gh workflow run "installer ISO" --ref main [-f digest=sha256:<digest>]`), and:

1. takes the digest `:testing` carries after `publish.yml` ran (a manual run takes a digest you name), and **verifies its signature with the pinned identity before building** (a wrong identity must fail);
2. copies that digest into the builder's store under the name the defaults expect, builds the [runtime](../tools/first-boot/runtime/Containerfile), and runs Image Builder 92 (pinned by digest) with `generic-iso`, as in the recipe above;
3. mounts the finished ISO and checks that the live root's image store holds the original manifest, byte for byte, with the digest it started from ([`embedded.py`](../tools/first-boot/embedded.py) is not used: it rejects the additional image store that Image Builder 92 configures, and is not loosened here);
4. writes `SHA256SUMS` and `manifest.json` (name, version, architecture, size, SHA-256, payload digest and commit, builder inputs, run) and signs both keylessly with `cosign sign-blob`; the certificate names `iso.yml@refs/heads/main` and the commit the run used.

The run keeps `alder-iso` (the ISO) for 7 days and `alder-iso-verification` (the checksum, the manifest and their `*.sigstore.json` bundles) for 30. Verify with:

```sh
cosign verify-blob --bundle SHA256SUMS.sigstore.json \
  --certificate-identity https://github.com/alderlinux/alder/.github/workflows/iso.yml@refs/heads/main \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com SHA256SUMS
sha256sum -c SHA256SUMS
```

The workflow has no credential but `GITHUB_TOKEN` (read the package, sign) and uploads nothing outside the run. Not covered by it: that the ISO installs or boots (#1104, #1105), the installer's own labels (the menu entry and ISO label still say "private rehearsal", #1194), the runtime's Fedora base (`fedora-bootc:45`, a mutable tag; its digest is recorded in the manifest) and the runtime's RPMs, which are fetched at build time and not frozen.

## Which component makes the installed machine enforce the signature policy (#1154)

**The installer runtime**, through a bootc install-configuration drop-in, not Anaconda and not the payload. Anaconda 45.30 runs `bootc install to-filesystem --source-imgref=... --target-imgref=...` and passes no `--enforce-container-sigpolicy`. With `--source-imgref`, bootc runs from the live runtime and reads its install configuration there (`/usr/lib/bootc/install/*.toml`), so the setting has to be in [the runtime's Containerfile](../tools/first-boot/runtime/Containerfile): `/usr/lib/bootc/install/50-alder-sigpolicy.toml` with `[install]` `enforce-container-sigpolicy = true`. [`check-runtime-sigpolicy.sh`](../tools/first-boot/check-runtime-sigpolicy.sh) checks the built runtime (`iso.yml` runs it after building it).

Observed, 21 December 2026, bootc 1.17.1 in a privileged container with a loop-mounted target and the payload in the local store, the same `to-filesystem --source-imgref=containers-storage:... --target-imgref=ghcr.io/alderlinux/alder:testing` command Anaconda runs (but `--bootloader=none`, not Anaconda, not booted):

| Runtime has the drop-in | Recorded origin (`ostree/deploy/default/deploy/*.origin`) |
| --- | --- |
| no | `container-image-reference=ostree-unverified-registry:ghcr.io/alderlinux/alder:testing` |
| yes | `container-image-reference=ostree-image-signed:docker://ghcr.io/alderlinux/alder:testing` |

On the installed machine, `bootc upgrade` then follows the payload's policy ([`image/README.md`](../image/README.md), "What an installed machine checks"): bootc 1.17.1's own pull path (`bootc internals ostree-container image pull ostree-image-signed:docker://...`) accepted an image signed by the policy's key and refused an unsigned one and one signed by another key; with Fedora's stock policy (default `insecureAcceptAnything`) it refuses to run at all, which is why the shipped policy's default is `reject`. **Not observed:** an Anaconda install, a booted installed machine, or the real `ghcr.io` reference (the package is private; a local registry stood in, with the policy's scope rewritten). The embedded source is still read without a signature check by design; the ISO's own checksum and signature (#158) authenticate the first deployment.

## #997 rehearsal

**Two private installed sign-ins, not a qualified installer.** After [earlier failures](evidence/first-boot/rehearsal.md), a [fresh 32 GiB offline VM](evidence/first-boot/deployment.md) completed encrypted installation and two target-only cold boots into Alder. The same ISO failed during deployment at 6 GiB ([#1065](https://github.com/alderlinux/alder/issues/1065)). A [separate diagnostic run](evidence/first-boot/deployment.md#deployment-space-error--december-19) observed a no-space error naming `/var/tmp`. [Smaller layers alone](evidence/first-boot/layers.md) did not get a fresh 6 GiB installation through software deployment. The [20 December live scratch retest](evidence/first-boot/scratch.md) did complete encrypted deployment and two independent cold logins at 6 GiB. The first greeter still defaulted to Plasma and Welcome did not remember opting out. The 32 GiB installation lacked effective zstd and had a failed remount unit; do not assume the new build fixed them. The [ISO 1 gate rerun](evidence/first-boot/iso1-gate.md) repeated the walk from freshly built bytes through two cold logins and recorded the installed state; the embedded-store inspector rejected the real medium. The checks below remain the acceptance criteria.

Disposable file-backed UEFI VMs only, read-only ISO, **no host storage or passthrough**, no NIC through second boot. Record recipe, commands, package/tool and firmware versions, ISO hash, runtime and payload digests, `T` and redacted logs. Fail closed on any mismatch.

| Case | Evidence required |
| --- | --- |
| Cancel | Medium cannot be selected. Review identifies target and changes. Cancel before commitment; compare full disk hashes before and after. |
| Fresh encrypted install | Explicit confirmation, user creation, offline completion. Remove ISO. Unlock, sign into Alder, use a terminal, log out and boot again. No development overlay or account, test SSH keys or local registry. Check `bootc status` digest and update source, failed units (including the [remount warning][offline]) and actual mounts. |
| Two disks | Repeat with a bootable synthetic bystander with known data and its own ESP. Verify it is byte-identical to its pre-install state, then boot it independently. Target must boot alone with fresh firmware variables and its own EFI files. |
| Layout and trust | Check one LUKS2 volume, zstd btrfs, separate root and `/var/home` subvolumes ([#253](https://github.com/alderlinux/alder/issues/253)). Repeat with Secure Boot. Separately allow test updates: signed A → B → A, reject an untrusted update, compare home marker checksum and subvolume ID. This does not test reinstall preservation. |

Keep installer and desktop verdicts separate. The [release inventory](evidence/first-boot/desktop-inventory.md) identifies missing desktop applications. Record the exact point reached even if the session is not yet usable. Missing signing or firmware coverage is **unverified**, not a pass. Require the installed-system evidence before recommending hardware. Reference-laptop qualification and signed, checksummed media (#158), image signing/provenance (#68) and promotion of the same digest (#157) remain separate. The [base](rfcs/2026-12-10-base-image-and-updates.md) and [release](rfcs/2026-12-10-releases-and-signing.md) RFCs remain drafts.

[atomic]: https://github.com/rhinstaller/anaconda-webui/blob/94/docs/release-notes/release-notes.rst?plain=1#L6-L36
[select]: https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/anaconda.py#L155-L232
[local]: https://github.com/rhinstaller/anaconda-webui/blob/94/webui-desktop#L105-L195
[ks]: https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/docs/release-notes/release-notes.rst?plain=1#L8-L28
[picker]: https://github.com/rhinstaller/anaconda-webui/blob/94/src/components/source/index.js#L20-L25
[steps]: https://github.com/rhinstaller/anaconda-webui/blob/94/docs/installation-steps.rst?plain=1#L52-L107
[kde]: https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/data/profile.d/fedora-kde.conf#L19-L29
[profile]: https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/data/profile.d/fedora.conf
[source]: https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/modules/payloads/source/bootc/bootc.py#L76-L103
[network]: https://github.com/rhinstaller/anaconda-webui/blob/94/src/components/network/NetworkConfiguration.jsx#L81-L95
[gtk-network]: https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/ui/gui/spokes/network.py#L1557-L1569
[migration]: https://github.com/osbuild/image-builder/blob/v92.0.0/doc/20-advanced/20-bootc/50-migration.md?plain=1#L85-L94
[alias]: https://github.com/osbuild/image-builder/blob/v92.0.0/data/distrodefs/bootc-generic/imagetypes.yaml#L206-L233
[example]: https://github.com/osbuild/image-builder/blob/v92.0.0/doc/20-advanced/20-bootc/10-isos.md?plain=1#L200-L320
[deps]: https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/anaconda.spec.in#L252-L318
[opener]: https://github.com/rhinstaller/anaconda-webui/blob/94/packaging/anaconda-webui.spec.in#L38-L66
[offline]: https://github.com/osbuild/image-builder/blob/v92.0.0/doc/20-advanced/20-bootc/10-isos.md?plain=1#L175-L196
[refs]: https://github.com/pykickstart/pykickstart/blob/r3.77/pykickstart/commands/bootc.py#L73-L103
[fetch]: https://github.com/bootc-dev/bootc/blob/v1.17.1/crates/lib/src/install.rs#L1871-L1873
[defaults]: https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/startup_utils.py#L461-L495
[deprecated]: https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/data/interactive-defaults.ks
[auto]: https://github.com/rhinstaller/anaconda-webui/blob/94/docs/release-notes/release-notes.rst?plain=1#L95-L108
[esp]: https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/modules/storage/platform.py#L187-L232
[deploy]: https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/modules/payloads/payload/rpm_ostree/installation.py#L846-L877
[storage]: https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/ui/gui/spokes/storage.py#L406-L449
[user]: https://github.com/rhinstaller/anaconda/blob/9be834bf2500afddedee3f8f4b3496a474241c32/pyanaconda/ui/gui/spokes/user.py#L467-L497
[bluefin]: https://github.com/projectbluefin/iso/blob/1d08f8054eb67deb10309dd5c75d5be0aafbde3b/.github/workflows/reusable-build-iso-anaconda.yml#L197-L219
[titan]: https://github.com/ublue-os/titanoboa/blob/840217d97bd0bc9a52466508c54d8dda5c5ba2fd/Justfile#L429-L447
[hook]: https://github.com/projectbluefin/iso/blob/1d08f8054eb67deb10309dd5c75d5be0aafbde3b/iso_files/configure_iso_anaconda.sh#L69-L155
