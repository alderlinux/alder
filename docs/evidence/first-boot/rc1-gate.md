# Release candidate 1: the CI-built ISO, installed, updated, rolled back

**21 December 2026 · private KVM VM, one run.** Receipt for the candidate checks of [#158](https://github.com/alderlinux/alder/issues/158) (with the carried checks of #74, #1154, #1194, #1258, #1118, and the follow-ups #1201, #1270, #1271, #1273, #1274, #1279). Synthetic credentials, disposable disk, no real hardware. Secure Boot not qualified (#1147). This is an observation of one candidate, not an approval; only the owner approves.

## The candidate

| | |
|---|---|
| ISO | `alder-testing-04ba7cc9f4b4-x86_64.iso`, **4,623,790,080 bytes** |
| SHA-256 | `57040895958c51a2e6e466499d3be93fddfa1e789cf04e25f5619d188370688a` |
| Built by | `iso.yml` run [50759879073](https://github.com/alderlinux/alder/actions/runs/50759879073) (workflow commit `4f3a585`), dispatched with the digest below |
| Payload | `ghcr.io/alderlinux/alder@sha256:2670c02770e682d80b9b87d87b4c2ccb1f00478ff69a409bd29e11aa54bc5165`, commit `04ba7cc` (drill 50750071436, publish 50755193492) |

The automatic `workflow_run` path built nothing: it looked for `:sha-<publish run's commit>`, not the commit publish pushed ([#1292](https://github.com/alderlinux/alder/issues/1292), fixed in #1293). The first dispatch failed because two runtime checks ran `podman run` with the default network on the runner (fixed in #1293 as well). The candidate is the second dispatch, built from `main` after that fix.

## Verification of the artifacts (commands from image/README.md)

- `sha256sum -c SHA256SUMS`: OK for the downloaded ISO (artifact zip downloaded with parallel range requests, the unzipped ISO was checked).
- `cosign verify-blob --bundle SHA256SUMS.sigstore.json` and the same for `manifest.json`, identity `https://github.com/alderlinux/alder/.github/workflows/iso.yml@refs/heads/main`, issuer `https://token.actions.githubusercontent.com` (cosign 3.1.7): **Verified OK** for both; a wrong identity (`other.yml`) is rejected.
- `gh attestation verify <iso> --repo alderlinux/alder --signer-workflow alderlinux/alder/.github/workflows/iso.yml --predicate-type https://spdx.dev/Document/v2.3`: passes (one attestation, signer `iso.yml@refs/heads/main`). The ISO has no SLSA provenance predicate (that verification fails; README promises only the SBOM).
- Payload: `cosign verify` with the publish identity passes for the digest; `cosign verify --key image/rootfs/usr/share/alder/alder-release.pub --insecure-ignore-tlog --new-bundle-format=false` passes too.
- `manifest.json` names the payload digest above. Exact size for #1128: 4,623,790,080 bytes.
- `image/check-access.sh ghcr.io/alderlinux/alder@sha256:2670c027...` (#1258): `ok: access defaults of /`, exit 0 (note printed: no firewall, [#1257](https://github.com/alderlinux/alder/issues/1257)).

## Install (encrypted, offline, whole disk)

KVM q35 + OVMF, 4 vCPU, 8 GiB, one 64 GiB virtio disk, no NIC, media on a CD-ROM. Every installer screen says **Alder Linux 26.12 (development) installation** ([welcome](rc/inst-1-welcome.png), [destination](rc/inst-2-destination.png), [account](rc/inst-3-account.png), [review](rc/inst-4-review.png)); no Fedora mark anywhere (#1194). The language list shows the Arabic entry readable (#1279). Review: 629 MB EFI, 2.15 GB ext4 `/boot`, 65.9 GB encrypted btrfs for `/` and `/home`; "layers needed: 93 (8.3 GB)"; installed in about 9 minutes. The [success screen](rc/inst-5-success.png) links `https://github.com/alderlinux/alder/issues` with a QR code, no Fedora forum link (#1271).

Limit: this VM used a single virtio-blk disk, so the review identified the target as "Virtio Block Device (vda), 68.7 GB". The full-WWN identification of #1144 and the cancellation and bystander checks of #1104 are in the next section, from a separate multi-disk run.

## Multi-disk walk: cancel, then install to one of three (#1104, #1144)

**21 December 2026 · second private KVM VM, same exact ISO** (copy verified against SHA-256 `57040895...688a` before use). q35 + OVMF, 4 vCPU, 8 GiB, no NIC, media on a CD-ROM, three virtio-SCSI disks with distinct synthetic WWNs, serials and the same vendor and product ("TestVM LocalDisk"):

| Disk | Size | WWN | Role | Content |
|---|---|---|---|---|
| sda | 16 GiB | `5000000000009876` | bystander 1 | the helper's synthetic bootable disk (`bystander.py prepare`: ESP with a GRUB marker image, data partition with `KEEP.TXT`) |
| sdb | 64 GiB | `5000000000001234` | **target** | blank |
| sdc | 32 GiB | `5000000000005555` | bystander 2, a "data disk" | GPT, 512 MiB ext4 labelled `PRECIOUS` holding 200 MB of random data, 256 MiB of random bytes in a second partition |

Whole-file SHA-256 of each disk was recorded before the walk and after each step (the helper's `rehearse.py` is built for an interactive GTK window and exactly two disks, so I drove its disk layout and `bystander.prepare`/`verify` myself with QMP screenshots and three disks; the host lacked mtools and grub-mkimage, so I unpacked the Ubuntu packages in a private directory for the prepare step).

1. **Destination screen:** no preselection ("No disks selected"); the picker lists exactly the three disks as "TestVM LocalDisk <full WWN> (sdX)" with sizes, and not the CD-ROM ([picker](rc/multidisk-1-picker.png)). Rescan keeps the same three identities and clears the selection. The installer shows model and WWN, not the serial.
2. **Cancel at review:** selected only sdb (...1234), encrypted, local account. The [review](rc/multidisk-2-review.png) reads "68.7 GB sdb (TestVM LocalDisk 5000000000001234)" and lists only sdb1 629 MB efi, sdb2 2.15 GB ext4 `/boot`, sdb3 65.9 GB encrypted btrfs `/` and `/home`. Chose Reboot, confirmed "Your progress will not be saved" ([dialog](rc/multidisk-3-cancel.png)); the guest powered off. **All three disks were byte-identical** (target included) to before.
3. **Install:** fresh boot of the same media, same identities (sdb is still ...1234), same selection, same review text, "Erase data and install". Storage, 93 layers (8.3 GB) and finalisation completed in about 18 minutes ([success](rc/multidisk-4-success.png), GitHub issues link, no Fedora link). The target now holds a 600 MiB EFI System Partition, 2 GiB `/boot` and a 61.4 GiB third partition. **Both bystanders' hashes were unchanged**, and the helper's `bystander.verify` booted bystander 1 on its own (read-only, fresh firmware variables) to its marker afterwards. The installed target was not booted again here (boot, update and rollback are covered by the main run on the same ISO).

Not run: the owner's real disk layout (several disks with real partitions, NVMe, multiple ESPs) and hardware; Secure Boot (#1147). The helper itself (`rehearse.py cancel|boot`) was not run as written, for the reason above; the checks it defines (cancel first, target-only plan, full-WWN match, bystander hashes, independent bystander boot) were performed by hand.

## Installed system

- Boots through the LUKS prompt (the known dracut "systemd-cryptsetup not found" line is still there; unlock works). The [greeter](rc/greeter.png) shows Alder's wallpaper (#1273). The first sign-in still preselects Plasma ([#1111](https://github.com/alderlinux/alder/issues/1111)); Alder was remembered at the next sign-ins.
- [Welcome](rc/desktop-welcome.png) opens; "Make it yours" opens System Settings on Colors ([screenshot](rc/make-it-yours.png)) (#1273).
- **F12 from a fresh login** opens the quick terminal on the first press ([screenshot](rc/f12-quick-terminal.png)); the prompt appeared a few seconds after the window (#1201). `alder-terminal --resident` was running: RSS 248,020 kB, PSS 126 MB (private dirty 92 MB) about two minutes after sign-in, after the first F12, unchanged (248,284 kB) a minute later. No budget exists for it; for scale `alder-taskbar` was 276 MB RSS and `alder-welcome` 562 MB. Measured once, in a VM, not a reference machine.
- **Keyring (#1274):** `~/.local/share/kwalletd` exists after the first sign-in (created with `kdewallet.salt`), SELinux is enforcing, home is `user_home_dir_t`, and the journal has no `pam_kwallet5` error. The wallet itself was not opened by an application, so "unlocks at sign-in" is shown only to the point of the directory and PAM.
- **Files (#1270)** on the bootc layout (`/` composefs, `/var/home` btrfs): Devices lists only `home` ([screenshot](rc/files-home-1270.png)); the status bar reads "49.5 GB free of 65.9 GB" against 49.36 GB from `statvfs` on `/var/home` (free space was dropping from the first-run Flatpak installs). Delete then Undo worked. The history age after Undo was **not observed** (no history surface found; split into [#1296](https://github.com/alderlinux/alder/issues/1296), not a candidate blocker).
- Origin `ostree-image-signed:docker://ghcr.io/alderlinux/alder:testing`; `bootc status` shows `signature: containerPolicy` (#74, #1154). The installed image digest reads `70ea46f8...`, not the payload's `2670c027...` (the embedded copy is re-serialised; the rule for matching is #1155).
- Access on the installed system: SELinux Enforcing, root password locked, one account (uid 1000, in wheel, `sudo` asks for a password), sshd, smb, nmb and cockpit **disabled** at boot. I started sshd by hand with my own key to drive the guest; that and the key are not the image's.
- Known and unchanged: `systemd-remount-fs.service` fails ([#1110](https://github.com/alderlinux/alder/issues/1110)); journal also shows `systemd-tmpfiles` read-only-filesystem errors for `/usr/local/sbin`.

## Update, refusal, rollback (connected, user-mode NIC)

1. `bootc upgrade` from `ghcr.io/alderlinux/alder:testing`: 65 layers present, 28 needed (2.9 GB), staged `sha256:287a8649f0b6cb1cb85a2bc2ae9252b26551daa037108e9e14bf2b3f7c294e2b` (commit `4f3a585`, published by publish run 50767620495 after its drill). Pulled under the container policy with no extra flags.
2. Reboot: booted the new digest, rollback slot holds the installed one, origin still `ostree-image-signed:`, the home file written before the update (`773a498f...`) intact, Alder session and F12 as before.
3. **Refusal:** `bootc switch ghcr.io/alderlinux/alder@sha256:ce177ecd...` (a published `sha-1e34305` image with no release-key signature): `A signature was required, but no signature exists`, nothing staged, booted and rollback deployments unchanged. **Not exercised:** an image signed by a wrong key (that would need pushing a deliberately mis-signed image into the public package; covered only by `publish.yml` and `check-sigpolicy.sh` in CI).
4. **Access after upgrade (#1118):** `check-access.sh` on `...@sha256:287a8649...`: `ok`, exit 0; installed-state items above were read on the updated deployment (SELinux, accounts, units).
5. `bootc rollback` and reboot: booted `70ea46f8...` again (`IMAGE_VERSION=sha-04ba7cc...`), the other deployment now the rollback, the home file hash unchanged, sign-in works.

## Not covered

The full #1105 walk beyond the items above (Groves, Terminal rows, Editor), a cold-boot Welcome opt-out, Secure Boot, real hardware, `bootc rollback` after a failing update, an interrupted download. Hardware is the owner's own install after publication.
