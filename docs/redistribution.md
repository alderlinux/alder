# What Alder redistributes, and on what terms

**Gate [#1117](https://github.com/alderlinux/alder/issues/1117), 20 December 2026. An inventory and recommendations, not a clearance.** The owner has not yet answered the checklist at the end. Not reviewed by a lawyer; nothing here is legal advice.

Publishing the image to a public registry, or the installer ISO to a download host, makes Alder a distributor of every byte in them. This page lists those bytes by class, says what each licence asks of a distributor, and separates what is copied by Alder from what a user's machine fetches from someone else. The machine-readable form is [`reference/redistribution.toml`](reference/redistribution.toml).

## What this is based on

| Source | What it gives | Limits |
| --- | --- | --- |
| [`image/Containerfile`](../image/Containerfile), [`image/kmods/build.sh`](../image/kmods/build.sh), [`image/rootfs/`](../image/rootfs/) at `fa30636` | What the recipe installs, from which repository | A recipe, not a build |
| A release image built locally on 13 December 2026 (commit `1b270bd`; the recipe differs from `fa30636` by one line), read with `rpm -qa` and `ls`, no network | The real package set: 1,537 RPM entries, of which 1,501 from Fedora, 21 from RPM Fusion, 9 from negativo17, 2 kernel-module packages built in the recipe and 4 keys; the licence files actually present | One week old. Not the candidate. No file-level scan: a package's licence tag was trusted |
| [`tools/first-boot/runtime/Containerfile`](../tools/first-boot/runtime/Containerfile) and [`docs/evidence/first-boot/`](evidence/first-boot/) | The installer runtime's package list and what its screens showed | The runtime image was **not** inspected; its dependency closure is unknown here |
| The licence texts named in each row, fetched on 20 December 2026 | The conditions | Read through a summarising fetch tool; the quotes are short |

Not done: the comparison against the signed SBOM ([#68](https://github.com/alderlinux/alder/issues/68)), which does not exist yet; a scan of the ISO; any check of the Flatpak apps' own contents. No CI workflow pushes an image or an ISO anywhere today.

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
| 3 | **NVIDIA userspace** (`nvidia-driver`, `-libs`, `-cuda`, `-cuda-libs`, `-common`: about 1 GB) and the **GSP firmware** in `nvidia-kmod-common` (108 MB) | negativo17 | [NVIDIA Driver License Agreement](https://www.nvidia.com/en-us/drivers/nvidia-license/), 25 February 2025, section 1.1(d): distribution is allowed for use with open-source kernels "provided that (i) the binary files thereof are not modified in any way … and (ii) this Agreement is provided to each SOFTWARE recipient" | conditions, **proprietary** | Binaries unmodified; the agreement goes with every copy | Yes: nothing modifies them (negativo17's spec turns stripping off), and `/usr/share/licenses/nvidia-driver/LICENSE` is in the image |
| 4 | NVIDIA kernel modules (`kmod-nvidia`, built in the `kmods` stage) | negativo17's `nvidia-kmod` source RPM; NVIDIA's open modules | `modinfo` says "Dual MIT/GPL" | free | Source for the GPL side | By pointing at the source RPM (row 13) |
| 5 | **Broadcom `wl`** (`kmod-wl`, built in the `kmods` stage, and `broadcom-wl`) | RPM Fusion nonfree | Broadcom's licence, in [Debian's copy](https://sources.debian.org/data/non-free/b/broadcom-sta/6.30.223.271-23/debian/copyright): section 2.1 "to reproduce and distribute the Software complete, unmodified and only for use with a Broadcom Product"; 2.3 "a copy of this Agreement accompanies such distribution". RPM Fusion's tag: "Redistributable, no modification permitted" | conditions, **proprietary** | The binary part unmodified; the agreement goes with it; only for Broadcom chips | The text is at `/usr/share/licenses/broadcom-wl/LICENSE.txt`. **Unclear:** RPM Fusion patches the driver so it builds on new kernels. Whether every patch stays outside the binary part was not read here |
| 6 | **Codecs**: RPM Fusion's `ffmpeg`, `ffmpeg-libs`, `libavcodec-freeworld`, `x264-libs`, `x265-libs`, `libde265`, `svt-hevc-libs`, `vvdec-libs`, `vvenc-libs`, `gstreamer1-plugins-bad-freeworld`, `-ugly`, `libheif-freeworld`, `qt-heif-image-plugin`, `mesa-va-drivers-freeworld`, `libfreeaptx`, `pipewire-codec-aptx`; Fedora's `fdk-aac-free`, `libldac` | RPM Fusion free; Fedora | GPL, LGPL, BSD, MIT (RPM tags) | free in copyright; **patent** | Copyright: as row 1. Patents: H.264, HEVC, VVC, AAC and aptX are covered by patents in some countries, and no licence from the patent pools comes with these packages. Fedora leaves them out for this reason | Nothing to meet: it is a risk to accept or not |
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

| # | Item | Class | Note |
| --- | --- | --- | --- |
| 15 | The payload: the release image above, embedded | as rows 1 to 14 | Every row applies to the ISO as well |
| 16 | The runtime: Anaconda, its WebUI, Cockpit, Firefox, GNOME Kiosk, dracut, GRUB, Fedora's signed shim, the kernel | free (Fedora packages); Firefox's name is Mozilla's mark and Fedora's unmodified build is used as is | Closure not inspected |
| 17 | **The installer shows "Fedora Linux 45"** on its first and review screens ([evidence](evidence/first-boot/identity.md)) | **mark: not acceptable on a public ISO** | A modified Fedora that installs something else cannot carry the name ([#1194](https://github.com/alderlinux/alder/issues/1194)) |

### Fetched on the user's machine

| # | Item | From | Class |
| --- | --- | --- | --- |
| 18 | Chrome, VS Code | Flathub's wrappers, which download Google's and Microsoft's own packages on the user's machine (`extra-data` in [Chrome's](https://github.com/flathub/com.google.Chrome/blob/master/com.google.Chrome.yaml) and [VS Code's](https://github.com/flathub/com.visualstudio.code/blob/master/com.visualstudio.code.yaml) manifests) | not ours. But they install at first boot without asking, while the [default apps RFC](rfcs/2026-12-10-default-apps.md) says "by the user's choice": a consent question for the [browser](rfcs/2026-12-10-default-browser.md) and [VS Code](rfcs/2026-12-10-vscode.md) RFCs, not a redistribution one |
| 19 | `org.freedesktop.Platform.codecs-extra`, Bazaar, GNOME's apps | Flathub | not ours |
| 20 | Container images a grove pulls | the registry the user names | not ours |

### Used to build, not shipped

Rust and its toolchain, `kernel-devel`, the `nvidia-kmod` and `wl-kmod` source RPMs, the RPM Fusion and negativo17 repository files (removed in the same layer), `librsvg`. The crates are the exception: they end up inside the binaries (row 12a).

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

## Source

Until the owner decides item F, this is where the source of what Alder distributes can be had:

- **Alder's own code, artwork and the bundled Distrobox scripts:** this repository, at the commit the image was built from.
- **Fedora's packages:** the source RPM named by `rpm -qi <package>` on an installed system, from [Fedora's build system](https://koji.fedoraproject.org/) and its source repositories.
- **RPM Fusion's packages:** the same, from [RPM Fusion](https://rpmfusion.org/).
- **The NVIDIA kernel modules:** negativo17's [`nvidia-kmod`](https://github.com/negativo17/nvidia-kmod) source RPM and NVIDIA's [open-gpu-kernel-modules](https://github.com/NVIDIA/open-gpu-kernel-modules).
- **On request:** open an issue in this repository naming the package and the image, and the project will supply the source.

## Owner: yes or no

Each line is the recommendation above. Tick to accept; anything else, say which option.

- [ ] **A.** NVIDIA's userspace and GSP firmware ship in the public image and ISO.
- [ ] **B.** Broadcom `wl` ships in the public image and ISO; RPM Fusion's patches are read against the licence before the first signed release.
- [ ] **C.** The codecs from RPM Fusion and OpenH264 ship in the public image and ISO, and the project accepts the patent risk.
- [ ] **D.** `unrar` ships.
- [ ] **E.** A third-party notices file is added to the image (#1193) before the first signed release; `:testing` images may be pushed without it until then.
- [ ] **F.** The "Source" section above is Alder's statement for now; mirroring source RPMs is decided at the first signed release.
- [ ] **G.** No public ISO until the installer stops calling itself Fedora Linux (#1194).
- [ ] **H.** The rule in `AGENTS.md` and the two RFCs is reworded to "nothing that may not be redistributed", with RPM Fusion and negativo17 named as accepted sources.

## What remains for this gate

The first acceptance item of #1117 is met in part (an inventory exists; it is a week-old image and a recipe, not the candidate, and the installer runtime was not inspected). The second waits for the answers above. The third waits for the signed SBOM (#68).
