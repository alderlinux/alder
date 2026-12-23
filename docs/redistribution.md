# What Alder redistributes, and on what terms

**Gate [#1117](https://github.com/alderlinux/alder/issues/1117), 20 December 2026 (installer runtime and SBOM comparison added the same day). An inventory and recommendations, not a clearance.** The owner has not yet answered the checklist at the end. Not reviewed by a lawyer; nothing here is legal advice.

Publishing the image to a public registry, or the installer ISO to a download host, makes Alder a distributor of every byte in them. This page lists those bytes by class, says what each licence asks of a distributor, and separates what is copied by Alder from what a user's machine fetches from someone else. The machine-readable form is [`reference/redistribution.toml`](reference/redistribution.toml).

## What this is based on

| Source | What it gives | Limits |
| --- | --- | --- |
| [`image/Containerfile`](../image/Containerfile), [`image/kmods/build.sh`](../image/kmods/build.sh), [`image/rootfs/`](../image/rootfs/) at `fa30636` | What the recipe installs, from which repository | A recipe, not a build |
| A release image built locally on 13 December 2026 (commit `1b270bd`; the recipe differs from `fa30636` by one line), read with `rpm -qa` and `ls`, no network | The real package set: 1,537 RPM entries, of which 1,501 from Fedora, 21 from RPM Fusion, 9 from negativo17, 2 kernel-module packages built in the recipe and 4 keys; the licence files actually present | One week old. Not the candidate. No file-level scan: a package's licence tag was trusted |
| [`tools/first-boot/runtime/Containerfile`](../tools/first-boot/runtime/Containerfile), built on 20 December 2026 at `bf66f0f` in a separate container store with `podman build --pull=never --layers=false` as the [builder notes](../tools/first-boot/README.md) say (`quay.io/fedora/fedora-bootc:45`, 4.78 GB), then read with `rpm -qa` and `ls`; [`check-runtime-identity.sh`](../tools/first-boot/check-runtime-identity.sh) passes | The installer runtime's real package closure: 1,101 RPMs, all from Fedora's repositories | Not the ISO: no ISO was assembled (no Image Builder run), so what `generic-iso` adds around the runtime is read from [`iso.yaml`](../tools/first-boot/runtime/iso.yaml) and the [media evidence](evidence/first-boot/media.md), not from the file. Fedora's repositories moved since the 15 December build, so versions differ from that record. No file-level scan |
| The SBOM that [#68](https://github.com/alderlinux/alder/issues/68) attests on the published image: image digest `sha256:4cd9ebc4b22f47cb721843a187dc97e61642f110c7129b2ad531078a8a4303ce`, built from `f520b30` by the publish run of 20 December 2026 ([`image/README.md`](../image/README.md#verifying-an-image)), SPDX 2.3 from `syft` 1.42.3, read from GitHub's attestation store | The package set as published: 1,541 RPM entries, plus 348 Go modules, 32 Python distributions and the kernel as separate entries | The attestation was read, **not** re-verified here (the package is private, so `gh attestation verify` has no image to pull); #68 records that verification. It lists what the RPM database lists, so it cannot see Alder's own binaries, crates, fonts or icons (see "Comparison with the signed SBOM") |
| The licence texts named in each row, fetched on 20 December 2026 | The conditions | Read through a summarising fetch tool; the quotes are short |

Not done: a built and scanned ISO; a file-level scan of anything; any check of the Flatpak apps' own contents. CI pushes the image to a private package and attests it ([#67](https://github.com/alderlinux/alder/issues/67), [#68](https://github.com/alderlinux/alder/issues/68)); no workflow builds or pushes an ISO.

## Three kinds of bytes

1. **In the image** (and therefore in the ISO, which embeds the same image): Alder copies and distributes these.
2. **In the installer runtime** only: Anaconda and what it needs to run from the ISO. Alder distributes these too.
3. **Fetched on the user's machine after install**: Flatpak apps and runtimes from Flathub, and through Flathub's `extra-data` from Google and Microsoft. Alder distributes a list of names, not the software.

## Inventory

Classes: **free** (redistributable, ordinary open-source terms), **conditions** (redistributable if something is done), **patent** (the licence allows it; patents are a separate risk), **mark** (a trademark matter), **not ours** (never in Alder's bytes).

### In the image

| # | Item | From | Licence (source) | Class | What it asks | Met today? |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | Base OS, kernel, Mesa, KWin and Plasma services, GTK, GNOME apps, CUPS, SANE, Samba, Podman, Flatpak and the rest: about 1,500 packages | Fedora 45 | GPL, LGPL, MIT, BSD, Apache-2.0, MPL and similar (each RPM's tag; texts under `/usr/share/licenses`, 1,028 directories) | free, with the usual copyleft condition | For GPL and LGPL binaries: the corresponding source, or a way to get it | Texts: yes. Source: only by pointing at Fedora (row 13) |
| 2 | Firmware: every `linux-firmware` subpackage, `alsa-sof-firmware`, `alsa-firmware`, `atmel-firmware`, `microcode_ctl`, Fedora's `nvidia-gpu-firmware` | Fedora 45 | `LicenseRef-Fedora-Firmware`; upstream accepts only firmware that is ["redistributable to anyone, royalty-free"](https://gitlab.com/kernel-firmware/linux-firmware/-/blob/main/README.md), with each licence in `WHENCE` | conditions | Unmodified, with the licence files | Yes: `linux-firmware-whence` and the licence directory are in the image |
| 3 | **NVIDIA userspace** (`nvidia-driver`, `-libs`, `-cuda`, `-cuda-libs`, `-common`: about 1 GB) and the **GSP firmware** in `nvidia-kmod-common` (108 MB). The SBOM also lists three more negativo17 packages: `nvidia-modprobe` and `nvidia-persistenced` (GPL-2.0) and `nvidia-driver-selinux` (GPL-3.0-only), which are free and need source like row 13 | negativo17 | [NVIDIA Driver License Agreement](https://www.nvidia.com/en-us/drivers/nvidia-license/), 25 February 2025, section 1.1(d): distribution is allowed for use with open-source kernels "provided that (i) the binary files thereof are not modified in any way … and (ii) this Agreement is provided to each SOFTWARE recipient" | conditions, **proprietary** | Binaries unmodified; the agreement goes with every copy | Yes: nothing modifies them (negativo17's spec turns stripping off), and `/usr/share/licenses/nvidia-driver/LICENSE` is in the image |
| 4 | NVIDIA kernel modules (`kmod-nvidia`, built in the `kmods` stage) | negativo17's `nvidia-kmod` source RPM; NVIDIA's open modules | `modinfo` says "Dual MIT/GPL"; the RPM's own tag, as the SBOM carries it, says "NVIDIA-License". The two disagree; the kernel module's source is open, but the tag is the one a scanner will report | free | Source for the GPL side | By pointing at the source RPM (row 13) |
| 5 | **Broadcom `wl`** (`kmod-wl`, built in the `kmods` stage, and `broadcom-wl`) | RPM Fusion nonfree | Broadcom's licence, in [Debian's copy](https://sources.debian.org/data/non-free/b/broadcom-sta/6.30.223.271-23/debian/copyright): section 2.1 "to reproduce and distribute the Software complete, unmodified and only for use with a Broadcom Product"; 2.3 "a copy of this Agreement accompanies such distribution". RPM Fusion's tag: "Redistributable, no modification permitted" | conditions, **proprietary** | The binary part unmodified; the agreement goes with it; only for Broadcom chips | The text is at `/usr/share/licenses/broadcom-wl/LICENSE.txt`. **Unclear:** RPM Fusion patches the driver so it builds on new kernels. Whether every patch stays outside the binary part was not read here |
| 6 | **Codecs**: RPM Fusion's `ffmpeg`, `ffmpeg-libs`, `libavcodec-freeworld`, `x264-libs`, `x265-libs`, `libde265`, `svt-hevc-libs`, `vvdec-libs`, `vvenc-libs`, `gstreamer1-plugins-bad-freeworld`, `-ugly`, `libavdevice`, `libheif-freeworld`, `qt-heif-image-plugin`, `mesa-va-drivers-freeworld`, `libfreeaptx`, `pipewire-codec-aptx`; Fedora's `fdk-aac-free`, `libldac` | RPM Fusion free; Fedora | GPL, LGPL, BSD, MIT (RPM tags) | free in copyright; **patent** | Copyright: as row 1. Patents: H.264, HEVC, VVC, AAC and aptX are covered by patents in some countries, and no licence from the patent pools comes with these packages. Fedora leaves them out for this reason | Nothing to meet: it is a risk to accept or not |
| 7 | **OpenH264** (`openh264`, `mozilla-openh264`, `gstreamer1-plugin-openh264`) | Fedora's build, served by Cisco (`fedora-cisco-openh264`) | BSD-2-Clause. Cisco's [binary licence](https://www.openh264.org/BINARY_LICENSE.txt) extends Cisco's patent licence only if the binary "is separately downloaded to an end user's device" and "not integrated into or combined with third party software prior to being downloaded" | free in copyright; **patent** | Baked into an image, Cisco's patent cover does not apply, which leaves it exactly where row 6 is | Same as row 6. `ffmpeg-libs`, `libavcodec-freeworld`, `libheif` and `qt6-qtwebengine` link `libopenh264`, so it cannot simply be removed; Fedora's stub `noopenh264` is the replacement |
| 8 | Intel VA-API drivers (`intel-media-driver`, `libva-intel-driver`), `libva-nvidia-driver` | RPM Fusion; Fedora | MIT, BSD, EPL (RPM tags) | free | Notices | Yes (package licence files) |
| 9 | `unrar` | RPM Fusion nonfree | RARLAB's licence ([EULA](https://www.rarlab.com/license.htm) 5.1 excepts "the UnRAR components" from the ban on distributing parts; the source may not be used "to re-create the RAR compression algorithm") | conditions, **proprietary** | Unmodified, with its licence | Yes: `/usr/share/licenses/unrar/license.txt` |
| 10 | Fonts from packages: Noto, Inter, JetBrains Mono, Liberation, Carlito, Caladea, DejaVu, Cantarell, Adwaita, URW base 35 | Fedora | OFL-1.1, Apache-2.0, Bitstream Vera, AGPL-3.0 with the font exception (RPM tags) | free | Licence text with the fonts; not sold alone | Yes (package licence files) |
| 11 | Fonts Alder copies in: Fraunces (`/usr/share/fonts/alder`), Inter and JetBrains Mono compiled into Groves | `design/fonts/`, `apps/groves/data/fonts/` | OFL-1.1 (texts beside the files) | conditions | Licence text with every copy | Yes: `Fraunces-OFL.txt` beside the font; both OFL texts in `/usr/share/licenses/groves/` |
| 12 | Alder's own binaries (shell, Groves, daemons), theme files, wallpapers, the mark, folder icons | this repository | GPL-3.0-only; artwork CC BY-SA 4.0; tokens MIT ([RFC](rfcs/2026-12-10-repository-and-licensing.md), accepted 20 December 2026) | free | Source: this public repository, at the commit the image was built from | Yes once the image names its commit (planned with [#68](https://github.com/alderlinux/alder/issues/68)) |
| 12a | **Crates linked into those binaries** (MIT, Apache-2.0, BSD, ISC, MPL-2.0, Zlib, Unicode-3.0: the allow list in [`deny.toml`](../deny.toml)) and the symbolic icons generated from Lucide (ISC) | crates.io; `design/assets/symbolic/` | Each crate's licence; [`LICENSE-Lucide.txt`](../design/assets/symbolic/LICENSE-Lucide.txt) | conditions | The copyright notice and licence text go with binary copies | **Yes** (#1193): `/usr/share/licenses/alder/` holds `THIRD-PARTY-NOTICES.txt` (generated from `Cargo.lock`, kept current by CI), Alder's `LICENSE`, `LICENSE-Lucide.txt` and `Fraunces-OFL.txt`; not yet built into an image |
| 12b | Distrobox's `distrobox-init`, `-export`, `-host-exec` 1.8.2.6, compiled into Groves and unpacked at run time | upstream, unmodified ([NOTICE](../apps/groves/data/distrobox/NOTICE.md)) | GPL-3.0-only | free | Source and licence | Yes: they are scripts (their own source), in this repository; GPL-3.0 text in `/usr/share/licenses/groves/LICENSE` |
| 13 | **Corresponding source for every GPL and LGPL binary above** | Fedora, RPM Fusion, negativo17 | GPL-2.0 section 3, GPL-3.0 section 6 | conditions | Give the source with the binary, or offer it. GPL-3.0 6(d) accepts a third party's server; GPL-2.0 does not say so, though every Fedora-based image relies on it | **Partly.** Alder mirrors no source and states no offer. See "Source" below |
| 14 | Fedora's name and logos | Fedora | [Trademark guidelines](https://docs.fedoraproject.org/en-US/legal/trademarks/): a modified distribution removes `fedora-logos`, `fedora-release` and `fedora-release-notes` | mark | No Fedora marks on a modified system | Yes for the image: it has `generic-logos`, `generic-release` and Alder's `os-release`. `image/README.md` still says the logos are present; that line is out of date. `EFI/fedora` is a directory name Fedora's signed shim expects |

Not in the image, checked: no Chrome, no VS Code, no Firefox, no `distrobox` package, no Microsoft fonts, no `fdk-aac` (non-free build), no `libdvdcss`, no HPLIP binary plugin, no Flatpak apps (`/var/lib/flatpak` holds an empty repository).

### In the installer ISO

The ISO is the release image embedded, and around it the **runtime**: a second, separate Fedora 45 root that boots into Anaconda. Built from [`tools/first-boot/runtime`](../tools/first-boot/runtime/Containerfile) on 20 December 2026 (see the table at the top), the runtime has **1,101 RPMs** (1,100 from Fedora's repositories, one `gpg-pubkey`) and about 4.2 GB under `/usr`. 890 of them are also in the image (by name); **211 are runtime only**. It has **no** RPM Fusion, negativo17, NVIDIA, Broadcom or `unrar` package, and no package with a licence tag that is not an ordinary open-source one: the only `LicenseRef` classes are `LicenseRef-Fedora-Firmware` (the firmware, as row 2) and `LicenseRef-Fedora-Public-Domain`. Its kernel is the image's kernel (`7.3.9-300.fc45`). The full list of the 211 is in the TOML file.

| # | Item | Class | Note |
| --- | --- | --- | --- |
| 15 | The payload: the release image above, embedded | as rows 1 to 14 | Every row applies to the ISO as well |
| 16 | The runtime's Fedora packages: Anaconda and its parts (`anaconda`, `-core`, `-gui`, `-tui`, `-webui`, `-dracut`, `blivet`, `libblockdev` plugins, `kdump-anaconda-addon`), Cockpit (`cockpit-ws`, `-bridge`, `-system`, `-storaged`, `-networkmanager`), GNOME Kiosk, Mutter, `gnome-remote-desktop`, dracut, `plymouth`, `stratisd`, `iscsi-initiator-utils`, `gdb`, `dnf`/`libdnf5` and their plugins, `xorriso`/`libisoburn`, `espeak-ng` and `speech-dispatcher`, `default-fonts-ar` with `google-noto-sans-arabic-vf-fonts` (236 KiB, SIL OFL, added 21 December 2026 for the language list, #1279; the 1,101 and 211 counts predate it and are not recounted), and the rest of the 211 | free | GPL, LGPL, MIT, BSD, MPL and similar, as row 1. The source condition (row 13) applies to these too, with the same answer: Fedora's source RPMs. Nothing in the 211 has a proprietary or "redistributable, unmodified" tag |
| 16a | **Firefox** and `firefox-langpacks` 162.0, with `mozilla-filesystem`: the browser Anaconda's WebUI renders in | free in copyright (MPL-1.1 / GPL-2.0 / LGPL-2 tag); **Mozilla's marks**; the build says Fedora | Fedora's own unmodified build, not a Mozilla binary. Its `distribution.ini` says `about=Mozilla Firefox for Fedora` and `app.distributor=fedora`. It runs in a kiosk, so the name is hardly shown, but the bytes carry both Mozilla's and Fedora's names (item I) |
| 16b | `ffmpeg-free`, `libavcodec-free`, `libavformat-free` and the other `-free` libav libraries, `libheif-ffmpeg`, `intel-mediasdk`, `intel-vpl-gpu-rt`; and, as in the image, `openh264` and `mozilla-openh264` | free in copyright; **patent** | Fedora's reduced ffmpeg, which leaves out the encumbered codecs the RPM Fusion build has, so the exposure is smaller than row 6. OpenH264 is row 7 again. The answer to C covers both |
| 16c | Firmware: `linux-firmware` and its subpackages, `microcode_ctl` | conditions | As row 2: unmodified, with `WHENCE`. Present in the runtime's own root |
| 16d | Boot chain: Fedora's signed `shim-x64` 16.1, `grub2-efi-x64` and `-cdboot` 2.12, `grub2-tools-extra`, the kernel and the dracut-built initramfs | free | Unmodified Fedora packages; `EFI/fedora` is the directory name the signed shim expects. Secure Boot is not claimed (deferred by the owner) |
| 16e | `fedora-repos`, `fedora-gpg-keys` (also in the image); the runtime moves its repository files to `/etc/anaconda.repos.d` | free | Configuration that names Fedora's repositories, accurately. Not a mark in the sense of row 14 |
| 16f | `generic-release`, `generic-logos`, Alder's `os-release` and `/.buildstamp` in the live root and the initramfs | mark: handled | The runtime replaces Fedora's release and logo packages and `check-runtime-identity.sh` passes on the built image: no `fedora-logos` or `fedora-release`, and the installer's `pixmaps` come from `generic-logos`. Anaconda's profile files are still named `fedora*.conf` and `anaconda_options.txt` says Fedora; these are file names and help text for a profile selected by `inst.profile=fedora`, not screens |
| 17 | The installer's screens showed "Fedora Linux 45" on 18 December ([evidence](evidence/first-boot/identity.md)) | mark | The recipe now sets the product to Alder Linux (#1194, 20 December). The identity check passes at the source level and on the built image; **no installer has been booted since**, so what the screens show now is not confirmed |
| 17a | What the ISO adds around the runtime: GRUB configuration (`iso.yaml`, entry "Install Alder"), the ISO 9660 structure, the squashfs of the runtime, the embedded payload and its manifest, an `implantisomd5` checksum | Alder's own configuration | Alder's text, under the repository's licence. The image-builder and `osbuild` tools that assemble the ISO are not on it |

### Fetched on the user's machine

| # | Item | From | Class |
| --- | --- | --- | --- |
| 18 | Chrome, VS Code | Flathub's wrappers, which download Google's and Microsoft's own packages on the user's machine (`extra-data` in [Chrome's](https://github.com/flathub/com.google.Chrome/blob/master/com.google.Chrome.yaml) and [VS Code's](https://github.com/flathub/com.visualstudio.code/blob/master/com.visualstudio.code.yaml) manifests) | not ours. But they install at first boot without asking, while the [default apps RFC](rfcs/2026-12-10-default-apps.md) says "by the user's choice": a consent question for the [browser](rfcs/2026-12-10-default-browser.md) and [VS Code](rfcs/2026-12-10-vscode.md) RFCs, not a redistribution one |
| 19 | `org.freedesktop.Platform.codecs-extra`, Bazaar, GNOME's apps | Flathub | not ours |
| 20 | Container images a grove pulls | the registry the user names | not ours |

### Used to build, not shipped

Rust and its toolchain, `kernel-devel`, the `nvidia-kmod` and `wl-kmod` source RPMs, the RPM Fusion repository files and the local repository of negativo17's pinned files (removed in the same layer), `librsvg`. The crates are the exception: they end up inside the binaries (row 12a).

## Comparison with the signed SBOM

Image `sha256:4cd9ebc4b22f` (`f520b30`, published 20 December 2026) against this inventory. The registry package is private, so the comparison is of the SBOM and the lists above, not of a pulled image.

**Counts.** 1,541 RPM entries (1,537 distinct names) against 1,537 in the 13 December read. Suppliers: 1,502 Fedora, 21 RPM Fusion, 9 negativo17, 9 with none stated. The 21 and the 9 are unchanged; the net change is four more Fedora packages since 13 December. The nine without a supplier are four `gpg-pubkey` entries, the two kernel modules built in the recipe, and three ghosts (below).

**In the SBOM, missing from the inventory** (now added above):

| Package | Supplier | Licence tag | What to do |
| --- | --- | --- | --- |
| `nvidia-modprobe`, `nvidia-persistenced` | negativo17 | GPL-2.0 | Source condition (row 13). Added to row 3 |
| `nvidia-driver-selinux` | negativo17 | GPL-3.0-only | Same |
| `libavdevice` | RPM Fusion | GPLv3 build | Already in the TOML's codecs list; added to row 6 of this page |

Everything else the inventory names as in the image, **is** in the SBOM, by name: all 21 RPM Fusion and all 9 negativo17 packages, the firmware, `openh264`, `mozilla-openh264`, `gstreamer1-plugin-openh264`, `fdk-aac-free`, `libldac`, `libva-nvidia-driver`, `generic-logos` and `generic-release`. The two kernel modules appear as `kmod-nvidia-7.3.9-300.fc45.x86_64` and `kmod-wl-7.3.9-300.fc45.x86_64`: the whole version string is in the *name* field, so a script that matches on `kmod-nvidia` finds nothing.

**In the inventory, not in the SBOM, and why:**

- Alder's own binaries, `groves`, theme, wallpapers, the mark, the notices directory, Fraunces, Inter and JetBrains Mono inside Groves, Lucide icons, Distrobox's scripts, the crates linked into the binaries (rows 11, 12, 12a, 12b). They are not RPMs; the SBOM reads the RPM database and finds none of them. **The SBOM does not describe Alder's own bytes**; the notices file (#1193) and this page do. See item J.
- Chrome, VS Code, Flathub apps, grove images (rows 18 to 20): never in the image, and indeed absent.
- The installer runtime (rows 15 to 17a): a different image, not in this SBOM.
- Build inputs: confirmed absent. No `cargo`, `rust`, `kernel-devel`, `librsvg2-tools`, RPM Fusion or negativo17 repository packages, no source RPMs.
- "Not in the image, checked" holds: no Chrome, `code`, Firefox, `distrobox`, `fdk-aac` (non-free build), `libdvdcss`, `fedora-logos`, `fedora-release`, `nautilus`.

**In the SBOM, not an inventory row, and fine:** 348 Go modules (inside Fedora packages such as `skopeo`; their licence is the RPM's), 32 Python distributions (dist-info inside Fedora's Python packages), `hplip` (GPL; HP's binary plugin is not there), `qemu-user-static` and its architectures (GPL, large), the firmware subpackages (`LicenseRef-Fedora-Firmware`).

**Ghosts and tag differences.**

- `dnf5`, `rpm-ostree` and a second `libtirpc` appear with no supplier and no licence. Their source is not the RPM database but copies of it under `/sysroot/ostree/repo/objects`. The recipe removes `dnf5` and `rpm-ostree`, and `image/check-no-pkgmgr.sh` checks that they are gone; the SBOM is wrong about the installed set, which is safe for licences but overstates. Filed as a [#68 follow-up](https://github.com/alderlinux/alder/issues/1249).
- `kmod-nvidia` is `LicenseRef-NVIDIA-License` in the SBOM; `modinfo` says Dual MIT/GPL (row 4).
- RPM Fusion's `ffmpeg` family is tagged `LicenseRef-GPLv3-`: the build is GPLv3, so Alder's GPL-3.0-only binaries and these are compatible, and no Alder binary links them.
- `unrar` is `LicenseRef-Freeware-with-further-limitations`; `broadcom-wl` and `kmod-wl` are `LicenseRef-Redistributable--no-modification-permitted`; the NVIDIA packages are `LicenseRef-NVIDIA-License`. These are the same proprietary-with-conditions items as before, and the only proprietary-with-conditions tags in the SBOM.

**Result.** The SBOM and the inventory agree on every third-party package; the differences are three small additions, one naming quirk, three ghost entries and the fact that the SBOM does not describe what Alder wrote. Nothing in the SBOM is a flatly non-redistributable package. This does not block publication on its own account; the owner's answers do.

## Precedent

Universal Blue publishes the same classes of software in public images on `ghcr.io`:

- **Codecs.** [`ublue-os/main`'s `packages.json`](https://github.com/ublue-os/main/blob/main/packages.json) adds `ffmpeg`, `ffmpeg-libs`, `libavcodec`, `fdk-aac`, `libfdk-aac`, `libheif` and `intel-vaapi-driver` to every image. [Aurora's package script](https://github.com/ublue-os/aurora/blob/main/build_scripts/base/01-packages.sh) installs `openh264` and negativo17's `ffmpeg` and `libfdk-aac`; Bazzite installs OpenH264 too. Bluefin's site says "All multimedia codecs included".
- **NVIDIA and Broadcom.** [`ublue-os/akmods`](https://github.com/ublue-os/akmods) builds and publishes `nvidia` and `nvidia-open` (from negativo17) and `wl` (from RPM Fusion nonfree) as images on `ghcr.io`, daily.
- **Fedora's marks.** [Bluefin's build](https://github.com/ublue-os/bluefin/blob/main/build_files/shared/build.sh) swaps `fedora-logos` for `generic-logos`; Aurora's tests list `fedora-logos` as "violates fedora trademark".
- **Source.** None of these projects mirrors source packages; they rely on Fedora's, RPM Fusion's and negativo17's.
- **Licence of the project itself.** Bluefin is Apache-2.0 and says "All incorporated components maintain their respective licenses and attributions".

Precedent shows what others consider tolerable. It is not permission.

## Problem items, options and a recommendation

| Item | Options | Recommended |
| --- | --- | --- |
| **A. NVIDIA userspace and firmware (row 3)** | (1) Ship as is. (2) A separate `alder-nvidia` image, as the [releases RFC](rfcs/2026-12-10-releases-and-signing.md) once sketched. (3) Fetch at first boot: not possible without a package manager on the host | **(1).** The licence allows it and both conditions are met. A variant only moves the same bytes to another name |
| **B. Broadcom `wl` (row 5)** | (1) Ship as is. (2) Drop it: only BCM43xx chips that `brcmfmac` and `b43` do not drive need it. (3) Ship, after reading RPM Fusion's patches against the "unmodified" clause | **(1)**, with (3) done before the first signed release. If none of the owner's machines has such a chip, (2) costs nothing and removes the weakest licence in the image |
| **C. Patent-encumbered codecs, OpenH264 included (rows 6, 7)** | (1) Ship as is and accept the patent risk. (2) Fedora's `ffmpeg-free` and `noopenh264` on the host; Flatpak apps still get codecs from Flathub at first boot, native apps and thumbnails lose H.264, HEVC and AAC. (3) Keep the codecs, swap only OpenH264 for `noopenh264` | **(1).** The owner's direction of 12 December already accepts this for the image; this asks whether it holds for a public one. (3) buys nothing while x264 is there |
| **D. `unrar` (row 9)** | (1) Ship. (2) Drop: `bsdtar` and `unar` already read RAR | **(1).** Freely distributable, text included |
| **E. Notices for crates and Lucide (row 12a)** | (1) Generate a notices file in the build and ship it ([#1193](https://github.com/alderlinux/alder/issues/1193)). (2) Leave it | **(1)**, before the first signed release. A condition that is not met today, cheap to meet |
| **F. Source for GPL and LGPL binaries (row 13)** | (1) This page as the statement: where each source lives, and that Alder supplies it on request; every pushed image records its package list (the SBOM, #68). (2) Also archive the source RPMs for each release beside the ISO (several GB per release). (3) Nothing | **(1) now, (2) decided at the first signed release.** It matches what comparable projects do, and does more than they do |
| **G. "Fedora Linux 45" in the installer (row 17)** | (1) Fix the installer's identity before any public ISO ([#1194](https://github.com/alderlinux/alder/issues/1194)). (2) Publish as a "Fedora Remix" with the statements Fedora requires | **(1).** It blocks a public ISO, not the registry push |
| **H. The written rule** | [`AGENTS.md`](../AGENTS.md), the [base image RFC](rfcs/2026-12-10-base-image-and-updates.md) and the [default apps RFC](rfcs/2026-12-10-default-apps.md) say nothing proprietary is in the image. Since 11 and 12 December the image has NVIDIA's driver, `wl`, `unrar` and RPM Fusion's codecs by owner direction. (1) Reword the rule to "nothing that may not be redistributed; proprietary drivers, firmware and codecs whose licences allow redistribution are in the image", and name RPM Fusion and negativo17 as accepted sources. (2) Keep the rule and remove the packages | **(1).** The rule and the image disagree today; only the owner can change a standing decision |
| **I. Firefox in the installer runtime (row 16a)** | (1) Ship it unmodified for the pre-alpha ISO and revisit at the first signed release. (2) Also override `distribution.ini` and the distributor preferences in the runtime recipe, so it does not say "for Fedora": this removes Fedora's name, not Mozilla's. (3) Replace the browser Anaconda's WebUI renders in: Fedora's installer depends on it, so this is a design change | **(1)**, with (2) done if the owner wants no "Fedora" string anywhere in the installer. Firefox is a Fedora-built binary and Mozilla's marks are theirs; whether Alder may pass Fedora's build on under another name is a question for someone who can answer it, not for this page |
| **J. The ISO and Alder's own bytes are not covered by the SBOM** | (1) Before a public ISO, attest a second SBOM (and the ISO's SHA-256 and a build provenance) for the runtime and the ISO, in a workflow like `publish.yml`, and add Alder's binaries by `cargo auditable` or by pointing to the notices file. (2) State on the release page that the SBOM covers the OS image's RPMs only. (3) Nothing | **(2) now, (1) before the public ISO.** The attested SBOM says nothing of the installer's 211 extra packages or of Alder's crates and fonts; the notices file and this page do, but they are not signed |

## The copy of negativo17's packages

negativo17.org is one server, and no image could be built while it was down ([#1464](https://github.com/alderlinux/alder/issues/1464)). So the project keeps a copy of exactly the files [`image/negativo17/packages.lock`](../image/negativo17/packages.lock) names, as a public OCI artifact beside the image (`ghcr.io/alderlinux/alder`, tags `rpms-negativo17-*`). Publishing it is distribution too:

- The files are negativo17's signed RPMs, byte for byte. NVIDIA's agreement (row 3) allows copies that are unmodified and carry the agreement; the `nvidia-driver` RPM in the same artifact carries it.
- Beside the RPMs the artifact holds only `packages.lock` and negativo17's public key.
- The source RPMs of the GPL packages (`nvidia-modprobe`, `nvidia-persistenced`, `nvidia-driver-selinux`, `nvidia-kmod`) are in the same copy. NVIDIA's userspace has no source to give.
- Only a workflow on `main` writes the copy, and no build trusts it: every file must have the sha256 in the lock and negativo17's signature, from the copy or from negativo17.
- Old tags are kept, so an earlier commit can still be built after negativo17 drops a version.

## Source

Decided under item F (2026-12-21) for now, this is where the source of what Alder distributes can be had:

- **Alder's own code, artwork and the bundled Distrobox scripts:** this repository, at the commit the image was built from.
- **Fedora's packages:** the source RPM named by `rpm -qi <package>` on an installed system, from [Fedora's build system](https://koji.fedoraproject.org/) and its source repositories.
- **RPM Fusion's packages:** the same, from [RPM Fusion](https://rpmfusion.org/).
- **The other negativo17 packages and the NVIDIA kernel modules:** the source RPMs in the copy above; also negativo17's [`nvidia-kmod`](https://github.com/negativo17/nvidia-kmod) source RPM and NVIDIA's [open-gpu-kernel-modules](https://github.com/NVIDIA/open-gpu-kernel-modules).
- **On request:** open an issue in this repository naming the package and the image, and the project will supply the source.

## Owner: yes or no

Each line is the recommendation above. Tick to accept; anything else, say which option.

- [x] **A.** NVIDIA's userspace and GSP firmware ship in the public image and ISO.
- [x] **B.** Broadcom `wl` ships in the public image and ISO; RPM Fusion's patches are read against the licence before the first signed release.
- [x] **C.** The codecs from RPM Fusion and OpenH264 ship in the public image and ISO, and the project accepts the patent risk.
- [x] **D.** `unrar` ships.
- [x] **E.** A third-party notices file is added to the image (#1193) before the first signed release; `:testing` images may be pushed without it until then.
- [x] **F.** The "Source" section above is Alder's statement for now; mirroring source RPMs is decided at the first signed release.
- [x] **G.** No public ISO until the installer stops calling itself Fedora Linux (#1194).
- [x] **H.** The rule in `AGENTS.md` and the two RFCs is reworded to "nothing that may not be redistributed", with RPM Fusion and negativo17 named as accepted sources.
- [x] **I.** Firefox ships unmodified in the installer runtime for the pre-alpha ISO, and is revisited at the first signed release.
- [x] **J.** The SBOM is stated to cover the OS image's RPMs only; an attested SBOM for the runtime and ISO comes before the public ISO.

Decided 2026-12-21: owner delegated; accepted as recommended. Provisional for pre-alpha; owner reviews later. E, G and J are done through #1193, #1194 and #1251; the runtime SBOM is attested in `iso.yml`.

## What remains for this gate

The inventory (payload and installer runtime) is met as far as RPM metadata goes; what it does not cover: no ISO was assembled, nothing was scanned at file level, and the licence tags were trusted. The owner's answers above are recorded (2026-12-21), so they no longer hold the gate. What is left is the re-check of the exact release inventory against the signed SBOM for the digest that is actually released, tracked in #158 and #1120. The comparison done here is of the image of 20 December (`sha256:4cd9ebc4b22f`); a later image will differ in a handful of packages. Two follow-ups stay open by the decisions themselves: B (RPM Fusion's `wl` patches read against the licence) and F (SRPM mirroring), both at the first signed release.
