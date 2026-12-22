#!/usr/bin/env bash
# usage: check-media.sh <image>
# "No friction" (owner direction, 12 December 2026): what a person would otherwise have to install
# or configure is in the image. Each assertion proves one thing is present and works as far as a
# container can show it: codecs decode and encode, hardware video drivers are there, image loaders
# for the modern formats, file systems and archives, phones, printing and scanning, Bluetooth audio
# codecs, the Samba server's configuration and its on-demand switch, fonts, firmware, fwupd, power.
# What needs hardware or a boot (a printer, a phone, a GPU, a Windows machine on the network) is
# listed in image/README.md ("Out of the box").
set -euo pipefail
img=${1:?usage: check-media.sh <image>}
podman run --rm -i --network=none "$img" bash -s <<'CHECK'
set -u
fail=0
bad() { echo "media check: $*" >&2; fail=1; }
have() { command -v "$1" >/dev/null 2>&1 || bad "no command $1"; }
pkg() { for p in "$@"; do rpm -q "$p" >/dev/null 2>&1 || bad "package $p is missing"; done; }
file_() { for f in "$@"; do ls $f >/dev/null 2>&1 || bad "no file $f"; done; }
enabled() { systemctl is-enabled "$1" >/dev/null 2>&1 || bad "$1 is not enabled"; }
not_enabled() { ! systemctl is-enabled "$1" >/dev/null 2>&1 || bad "$1 is enabled (it must start only on demand)"; }

# ---- ffmpeg: RPM Fusion's full build replaces Fedora's -free libraries --------------------------
pkg ffmpeg libavcodec-freeworld libheif-freeworld
! rpm -q ffmpeg-free libavcodec-free >/dev/null 2>&1 || bad "Fedora's ffmpeg-free/libavcodec-free is still installed beside RPM Fusion's"
enc=$(ffmpeg -hide_banner -encoders 2>/dev/null || true); dec=$(ffmpeg -hide_banner -decoders 2>/dev/null || true)
for e in libx264 libx265 libfdk_aac aac libmp3lame libvpx-vp9 libopus h264_vaapi hevc_vaapi h264_nvenc hevc_nvenc; do
  grep -qE "^ [A-Z.]+ $e " <<<"$enc" || bad "ffmpeg has no encoder $e"
done
for d in h264 hevc aac mp3 ac3 eac3 vp9 av1 wmv3 vc1 mpeg2video; do
  grep -qE "^ [A-Z.]+ $d " <<<"$dec" || bad "ffmpeg has no decoder $d"
done
ffmpeg -hide_banner -codecs 2>/dev/null | grep -q libx264 || bad "ffmpeg -codecs does not show libx264"
have ffmpegthumbnailer

# ---- GStreamer ------------------------------------------------------------------------------------
for e in avdec_h264 avdec_h265 avdec_aac avdec_ac3 avdec_wmv3 x264enc x265enc openh264dec openh264enc \
         mpeg2dec mpg123audiodec lamemp3enc fdkaacdec; do
  gst-inspect-1.0 "$e" >/dev/null 2>&1 || bad "GStreamer element $e is missing"
done
# The VA-API elements (vah264dec, ...) register only where a GPU exists; the plugin that holds them must be there.
gst-inspect-1.0 va >/dev/null 2>&1 || bad "the GStreamer VA-API plugin is missing"
gst-inspect-1.0 qtdemux matroskademux avidemux flvdemux >/dev/null 2>&1 || bad "a GStreamer demuxer is missing"

# ---- Hardware video decode and encode (needs a GPU to run; the drivers must be there) --------------
pkg mesa-va-drivers-freeworld intel-media-driver libva-intel-driver libva-nvidia-driver libva-utils vdpauinfo
# libva searches /usr/lib64/dri, dri-freeworld (RPM Fusion's Mesa) and dri-nonfree (Intel's iHD).
file_ /usr/lib64/dri-freeworld/radeonsi_drv_video.so /usr/lib64/dri-nonfree/iHD_drv_video.so /usr/lib64/dri/i965_drv_video.so /usr/lib64/dri/nvidia_drv_video.so
strings_=$(python3 -c 'import re;print(" ".join(m.decode() for m in set(re.findall(rb"/usr/lib64/dri[a-z-]*",open("/usr/lib64/libva.so.2","rb").read()))))')
for d in dri-freeworld dri-nonfree; do grep -q "$d" <<<"$strings_" || bad "libva does not search /usr/lib64/$d"; done
# VDPAU: Mesa 25.3 dropped its VDPAU drivers, so Fedora 45 has no mesa-vdpau-drivers(-freeworld) to install;
# VA-API is the path (NVIDIA's own VDPAU comes with its driver).

# ---- Image formats ----------------------------------------------------------------------------------
for l in glycin-heif glycin-jxl glycin-svg glycin-image-rs; do file_ "/usr/libexec/glycin-loaders/*/$l"; done
pkg libheif libheif-freeworld libavif libjxl libwebp glycin-thumbnailer kf6-kimageformats qt6-qtimageformats qt-heif-image-plugin
dec=$(heif-dec --list-decoders 2>&1 || true)
grep -qi "libde265" <<<"$dec" || bad "libheif cannot decode HEVC (HEIC from phones)"
grep -qiE "dav1d|aom" <<<"$dec" || bad "libheif cannot decode AV1 (AVIF)"
for p in kimg_avif kimg_heif kimg_jxl libqwebp libqtiff; do file_ "/usr/lib64/qt6/plugins/imageformats/$p.so"; done
have avifdec; have djxl; have dwebp

# ---- File systems and archives --------------------------------------------------------------------
pkg ntfs-3g ntfsprogs exfatprogs dosfstools udftools cifs-utils fuse-sshfs
have mkfs.exfat; have fsck.exfat; have mount.ntfs-3g; have ntfsfix; have mkfs.ntfs; have mount.cifs; have mkfs.vfat
for c in unrar 7z bsdtar zip unzip unar lsar xz zstd bzip2 gzip cpio; do have "$c"; done
t=$(mktemp -d); cd "$t"; echo hello > a; 7z a x.7z a >/dev/null && bsdtar -tf x.7z | grep -q '^a$' || bad "bsdtar cannot read a 7z archive"
unrar 2>&1 | grep -qi 'unrar' || bad "unrar does not run"
cd /

# ---- Phones: iOS and MTP (Android) -----------------------------------------------------------------
pkg libimobiledevice libimobiledevice-utils usbmuxd ifuse libmtp gvfs-mtp gvfs-afc gvfs-gphoto2
have idevice_id; have ifuse; have usbmuxd; file_ /usr/lib/udev/rules.d/*usbmuxd* /usr/lib/udev/rules.d/*libmtp*

# ---- Printing and scanning ------------------------------------------------------------------------
pkg cups cups-filters cups-filters-driverless cups-browsed ipp-usb gutenprint-cups hplip foomatic foomatic-db-ppds avahi nss-mdns \
    sane-backends sane-backends-drivers-scanners sane-airscan libsane-hpaio bluez-cups
file_ /usr/sbin/cupsd /usr/lib/cups/backend/driverless /usr/lib/cups/filter/foomatic-rip /usr/lib/cups/filter/rastertogutenprint* \
      /usr/lib/cups/backend/hp /usr/lib/cups/backend/ipp /usr/lib/cups/backend/dnssd '/usr/lib64/sane/libsane-airscan.so*'
have ipp-usb; have scanimage; have gs
enabled cups.socket; enabled cups.path; enabled cups-browsed.service; enabled avahi-daemon.service
grep -q '^hosts:.*mdns4_minimal' /etc/nsswitch.conf || bad ".local names do not resolve: nss-mdns is not in nsswitch.conf"
file_ '/usr/lib64/libnss_mdns4_minimal.so*'
printf 'airscan\nhpaio\n' | while read -r b; do grep -rqs "^$b" /etc/sane.d/dll.conf /etc/sane.d/dll.d/ || bad "SANE backend $b is not enabled in dll.conf"; done

# ---- Bluetooth ------------------------------------------------------------------------------------
pkg bluez bluez-obexd pipewire-codec-aptx libldac libfreeaptx fdk-aac-free pipewire-alsa pipewire-jack-audio-connection-kit pipewire-v4l2
file_ /usr/libexec/bluetooth/bluetoothd /usr/libexec/bluetooth/obexd
enabled bluetooth.service
for c in sbc aac aptx ldac lc3 faststream hfp-msbc hfp-cvsd g722 opus; do file_ "/usr/lib64/spa-0.2/bluez5/libspa-codec-bluez5-$c.so"; done
# HFP and HSP (headset calls) are WirePlumber's native backend, which is its default; nothing may turn it off.
! grep -rqs 'hfphsp-backend.*none' /usr/share/wireplumber /etc/wireplumber || bad "WirePlumber's headset backend is disabled"

# ---- Sharing: Samba usershares, wsdd -----------------------------------------------------------------
pkg samba samba-usershares samba-client samba-common-tools wsdd
have smbd; have net; have smbclient; have wsdd; have testparm
out=$(testparm -sv 2>/dev/null) || bad "testparm rejects /etc/samba/smb.conf"
for kv in 'usershare allow guests = Yes' 'usershare max shares = 100' 'usershare path = /var/lib/samba/usershares' 'disable netbios = Yes' 'map to guest = Bad User'; do
  grep -q "$kv" <<<"$out" || bad "smb.conf lacks: $kv"
done
! grep -qE '^\[(homes|printers|print\$)\]' /etc/samba/smb.conf || bad "smb.conf shares homes or printers"
grep -q 'usershare path' /etc/samba/smb.conf && ! grep -q '^\s*include' /etc/samba/smb.conf || bad "smb.conf must not include other files"
systemd-tmpfiles --create /usr/lib/tmpfiles.d/alder-samba.conf 2>/dev/null
m=$(stat -c %a /var/lib/samba/usershares); [ "$m" = 1777 ] || bad "usershare directory is mode $m, not 1777 (normal users could not share)"
for u in smb.service wsdd.service nmb.service; do not_enabled "$u"; done
enabled alder-sharing.path; enabled alder-sharing.service
systemd-analyze verify /usr/lib/systemd/system/alder-sharing.path /usr/lib/systemd/system/alder-sharing.service 2>&1 | grep -v "^$" && bad "alder-sharing units do not verify"
# The switch: with a share it starts smb and wsdd, with none it stops them (systemctl is a stub here).
sw=$(mktemp -d); mkdir "$sw/bin" "$sw/shares"
printf '#!/bin/sh\necho "$@" >> %s/log\n' "$sw" > "$sw/bin/systemctl"; chmod +x "$sw/bin/systemctl"
printf '#!/bin/sh\necho "$@" >> %s/fwlog\n' "$sw" > "$sw/bin/firewall-cmd"; chmod +x "$sw/bin/firewall-cmd"
PATH=$sw/bin:$PATH ALDER_USERSHARES=$sw/shares /usr/libexec/alder-sharing-sync
[ "$(grep -c -- '--remove-service=' "$sw/fwlog")" = 4 ] && ! grep -q -- '--add-service\|public' "$sw/fwlog" || bad "with nothing shared the firewall is not closed: $(tr '\n' ';' < "$sw/fwlog")"
: > "$sw/fwlog"
touch "$sw/shares/music"
PATH=$sw/bin:$PATH ALDER_USERSHARES=$sw/shares /usr/libexec/alder-sharing-sync
[ "$(cat "$sw/log")" = "$(printf 'stop wsdd.service smb.service\nstart smb.service wsdd.service')" ] || bad "alder-sharing-sync does the wrong thing: $(cat "$sw/log" | tr '\n' ';')"
[ "$(sort "$sw/fwlog" | tr '\n' ';')" = "$(for z in home work; do for s in samba wsdd; do echo "-q --zone=$z --add-service=$s"; done; done | sort | tr '\n' ';')" ] \
  || bad "with a share the firewall is not opened on home and work only: $(tr '\n' ';' < "$sw/fwlog")"
# A normal user can create a usershare (the SID, not "Everyone": a name needs smbd to be running).
if useradd -m shareuser 2>/dev/null; then
  mkdir /home/shareuser/Pub; chown shareuser: /home/shareuser/Pub; rm -f /var/lib/samba/usershares/*
  su shareuser -c 'KRB5_CONFIG=/dev/null net usershare add pub /home/shareuser/Pub hello S-1-1-0:R guest_ok=y' >/dev/null 2>&1 \
    && grep -q 'path=/home/shareuser/Pub' /var/lib/samba/usershares/pub || bad "a normal user cannot create a usershare"
fi

# ---- Fonts ------------------------------------------------------------------------------------------
m() { fc-match "$1" family 2>/dev/null; }
[ "$(m Arial)" = "Liberation Sans" ] || bad "Arial does not map to Liberation Sans (got $(m Arial))"
[ "$(m 'Times New Roman')" = "Liberation Serif" ] || bad "Times New Roman does not map to Liberation Serif"
[ "$(m 'Courier New')" = "Liberation Mono" ] || bad "Courier New does not map to Liberation Mono"
[ "$(m Calibri)" = "Carlito" ] || bad "Calibri does not map to Carlito"
[ "$(m Cambria)" = "Caladea" ] || bad "Cambria does not map to Caladea"
for l in ja zh-cn zh-tw ko ar he hi th ru el; do fc-list ":lang=$l" family | grep -q . || bad "no font covers $l"; done
fc-list | grep -qi 'Noto Sans CJK' || bad "Noto Sans CJK is missing"
fc-list | grep -qi 'Noto Color Emoji' || bad "Noto Color Emoji is missing"
[ "$(fc-match 'emoji' family)" = "Noto Color Emoji" ] || bad "the emoji family is not Noto Color Emoji ($(fc-match emoji family))"

# ---- Firmware, updates, power, network ----------------------------------------------------------------
pkg linux-firmware amd-gpu-firmware amd-ucode-firmware atheros-firmware brcmfmac-firmware intel-audio-firmware intel-gpu-firmware \
    iwlwifi-dvm-firmware iwlwifi-mvm-firmware iwlwifi-mld-firmware iwlbluetooth-firmware mediatek-firmware mt7xxx-firmware nvidia-gpu-firmware \
    nxpwireless-firmware realtek-firmware qcom-firmware tiwilink-firmware alsa-sof-firmware libertas-firmware
file_ '/usr/lib/firmware/iwlwifi-*' '/usr/lib/firmware/rtw89' '/usr/lib/firmware/mediatek' '/usr/lib/firmware/ath11k' '/usr/lib/firmware/brcm' '/usr/lib/firmware/intel/sof*'
pkg fwupd fwupd-efi
have fwupdmgr; enabled fwupd-refresh.timer
pkg power-profiles-daemon thermald zram-generator-defaults irqbalance
have powerprofilesctl
file_ /usr/lib/systemd/zram-generator.conf
pkg libinput-utils; have libinput
pkg NetworkManager-wwan NetworkManager-bluetooth ModemManager usb_modeswitch mobile-broadband-provider-info \
    plasma-nm-openvpn plasma-nm-openconnect plasma-nm-l2tp plasma-nm-pptp NetworkManager-openvpn NetworkManager-openconnect NetworkManager-l2tp NetworkManager-pptp
file_ '/usr/lib/NetworkManager/VPN/nm-openvpn-service.name'
pkg bash-completion man-db rsync nano wl-clipboard xdg-user-dirs

[ "$fail" = 0 ] && echo "ok: codecs, hardware video, image loaders, file systems, archives, phones, printing, scanning, Bluetooth audio, sharing, fonts, firmware, fwupd and power are in the image"
exit "$fail"
CHECK
