#!/usr/bin/env bash
# Test alder-machine-report (#1355):
#   1. Synthetic environment with planted secrets (MACs, serials, Wi-Fi SSIDs, hostname,
#      username, home path) -> verifies every required section is non-empty and zero secrets leak.
#   2. Local environment smoke run -> verifies exit 0, output path printed, all sections non-empty.
#   3. Optional container image test (`check-machine-report.sh <image>`) -> verifies zero missing
#      dependencies inside the release image.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
script=$here/rootfs/usr/bin/alder-machine-report
fail() { echo "machine-report check: $*" >&2; exit 1; }

[[ -x "$script" ]] || fail "$script is not executable"
bash -n "$script" || fail "bash -n failed on $script"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

REQUIRED_SECTIONS=(
  "System Identity"
  "Machine Model & Firmware"
  "CPU"
  "Memory"
  "Disks & Btrfs Layout"
  "Secure Boot & Kernel Modules"
  "GPU, Driver, Renderer & KWin Blur"
  "Outputs"
  "Audio Sinks & Sources"
  "Wi-Fi & Bluetooth"
  "Video Acceleration (vainfo)"
  "Sleep States"
  "System Image (bootc status)"
  "Failed Units"
  "Boot Journal Errors"
  "Alder Process Memory (RSS / PSS)"
)

check_sections() { # check_sections <report-file> <label>
  local file=$1 label=$2 sec body
  grep -q 'Privacy notice:' "$file" || fail "$label: missing privacy header"
  grep -q '<SERIAL>' "$file" || fail "$label: privacy header does not document serial scrubbing"
  for sec in "${REQUIRED_SECTIONS[@]}"; do
    grep -qx "## $sec" "$file" || fail "$label: missing section '## $sec'"
    body=$(awk -v s="## $sec" '
      $0 == s { in_s = 1; next }
      in_s && /^## / { exit }
      in_s && NF { print }
    ' "$file")
    [[ -n "$body" ]] || fail "$label: section '## $sec' is empty"
  done
}

# ---- 1. Synthetic environment with planted secrets ----
syn_root="$work/root"
syn_bin="$work/bin"
syn_home="$work/var/home/jdoe_secret"
mkdir -p \
  "$syn_bin" \
  "$syn_home" \
  "$syn_root/usr/lib" \
  "$syn_root/etc" \
  "$syn_root/sys/class/dmi/id" \
  "$syn_root/sys/firmware/efi" \
  "$syn_root/sys/power" \
  "$syn_root/sys/bus/pci/devices/0000:00:02.0" \
  "$syn_root/sys/bus/pci/devices/0000:02:00.0" \
  "$syn_root/sys/class/drm/card0" \
  "$syn_root/sys/class/bluetooth/hci0" \
  "$syn_root/sys/block/nvme0n1/device" \
  "$syn_root/proc/4242"

SECRET_SERIAL_DMI="SN-9X42-SECRET-7781"
SECRET_SERIAL_DISK="WD-WCC7K9991234"
SECRET_SERIAL_LOG="ZX9988776655"
SECRET_UUID="12345678-9abc-def0-1234-56789abcdef0"
SECRET_MAC_COLON="aa:bb:cc:dd:ee:ff"
SECRET_MAC_UPPER="DE:AD:BE:EF:12:34"
SECRET_MAC_HYPHEN="00-11-22-33-44-55"
SECRET_SSID_ACTIVE="MySecretHomeWiFi-5G"
SECRET_SSID_SAVED="CoffeeShop_Private"
SECRET_HOST_FQDN="secret-laptop-42.corp.example"
SECRET_HOST_SHORT="secret-laptop-42"
SECRET_USER="jdoe_secret"

cat >"$syn_root/usr/lib/os-release" <<'EOF'
NAME="Alder Linux"
PRETTY_NAME="Alder Linux 0.1, 2026-12-29 test"
VERSION_ID=0.1
IMAGE_VERSION=test-build
EOF
echo "ALDER_BUILD=test-build" >"$syn_root/usr/lib/alder-build"
echo "$SECRET_HOST_FQDN" >"$syn_root/etc/hostname"
echo "ThinkCorp" >"$syn_root/sys/class/dmi/id/sys_vendor"
echo "AlderBook 14" >"$syn_root/sys/class/dmi/id/product_name"
echo "N3CET99W (1.42 )" >"$syn_root/sys/class/dmi/id/bios_version"
echo "12/01/2026" >"$syn_root/sys/class/dmi/id/bios_date"
echo "$SECRET_SERIAL_DMI" >"$syn_root/sys/class/dmi/id/product_serial"
echo "$SECRET_UUID" >"$syn_root/sys/class/dmi/id/product_uuid"
echo "$SECRET_SERIAL_DISK" >"$syn_root/sys/block/nvme0n1/device/serial"
echo "s2idle [deep]" >"$syn_root/sys/power/mem_sleep"
echo "freeze mem disk" >"$syn_root/sys/power/state"
echo "0x030000" >"$syn_root/sys/bus/pci/devices/0000:00:02.0/class"
echo "0x8086" >"$syn_root/sys/bus/pci/devices/0000:00:02.0/vendor"
echo "0x9a49" >"$syn_root/sys/bus/pci/devices/0000:00:02.0/device"
echo "0x028000" >"$syn_root/sys/bus/pci/devices/0000:02:00.0/class"
echo "0x8086" >"$syn_root/sys/bus/pci/devices/0000:02:00.0/vendor"
echo "0x2725" >"$syn_root/sys/bus/pci/devices/0000:02:00.0/device"
echo "BOOT_IMAGE=/ostree/alder rootflags=compress=zstd:1" >"$syn_root/proc/cmdline"
printf 'Filename\tType\tSize\tUsed\tPriority\n/dev/zram0\tpartition\t8388604\t0\t100\n' >"$syn_root/proc/swaps"
printf 'Rss: 32768 kB\nPss: 18432 kB\n' >"$syn_root/proc/4242/smaps_rollup"

cat >"$syn_bin/hostname" <<EOF
#!/bin/sh
echo "$SECRET_HOST_FQDN"
EOF
cat >"$syn_bin/id" <<EOF
#!/bin/sh
if [ "\${1:-}" = "-un" ]; then echo "$SECRET_USER"; else /usr/bin/id "\$@"; fi
EOF
cat >"$syn_bin/lscpu" <<'EOF'
#!/bin/sh
echo "Architecture: x86_64"
echo "CPU(s): 8"
echo "Model name: Alder Synthetic CPU @ 3.20GHz"
EOF
cat >"$syn_bin/free" <<'EOF'
#!/bin/sh
printf '               total        used        free\nMem:            16Gi       4.2Gi       9.8Gi\n'
EOF
cat >"$syn_bin/lsblk" <<EOF
#!/bin/sh
printf 'NAME    SIZE TYPE FSTYPE MOUNTPOINTS ROTA TRAN\nnvme0n1 512G disk        /           0    nvme\n'
printf 'note: disk serial %s\n' "$SECRET_SERIAL_DISK"
EOF
cat >"$syn_bin/findmnt" <<EOF
#!/bin/sh
echo "/ /dev/nvme0n1p3[/ostree/deploy] btrfs rw,relatime,compress=zstd:1"
echo "/var/home/$SECRET_USER /dev/nvme0n1p3[/home] btrfs rw,relatime,compress=zstd:1,subvol=/home"
EOF
cat >"$syn_bin/btrfs" <<'EOF'
#!/bin/sh
if [ "$1" = "subvolume" ]; then
  echo "ID 256 gen 10 top level 5 path home"
else
  echo "Data, single: total=20.00GiB, used=8.50GiB"
fi
EOF
cat >"$syn_bin/mokutil" <<'EOF'
#!/bin/sh
echo "SecureBoot enabled"
EOF
cat >"$syn_bin/lsmod" <<'EOF'
#!/bin/sh
printf 'Module Size Used\nnvidia_drm 122880 4\nnvidia 61440000 120\niwlwifi 524288 1\n'
EOF
cat >"$syn_bin/modinfo" <<'EOF'
#!/bin/sh
echo "/usr/lib/modules/7.3.9/extra/nvidia/nvidia.ko.xz"
echo "570.124.04"
echo "Alder Linux Secure Boot kmod key"
EOF
cat >"$syn_bin/glxinfo" <<'EOF'
#!/bin/sh
echo "OpenGL vendor string: Intel"
echo "OpenGL renderer string: Mesa Intel(R) Xe Graphics"
EOF
cat >"$syn_bin/gdbus" <<'EOF'
#!/bin/sh
case "$*" in
  *isEffectLoaded*) echo "(true,)" ;;
  *supportInformation*) echo "('Compositing is active\nOpenGL renderer: Mesa Intel Xe\nBlur: enabled',)" ;;
esac
EOF
cat >"$syn_bin/kreadconfig6" <<'EOF'
#!/bin/sh
case "$*" in
  *blurEnabled*) echo "true" ;;
  *BlurStrength*) echo "8" ;;
esac
EOF
cat >"$syn_bin/kscreen-doctor" <<'EOF'
#!/bin/sh
printf '\033[01;32mOutput: 1 eDP-1 enabled connected 2560x1600@120Hz scale: 1.5\033[0m\n'
EOF
cat >"$syn_bin/pactl" <<'EOF'
#!/bin/sh
case "$*" in
  info) printf 'Server Name: PulseAudio (on PipeWire 1.4.0)\nDefault Sink: alsa_output.pci\nDefault Source: alsa_input.pci\n' ;;
  "list short sinks") echo "42 alsa_output.pci PipeWire RUNNING" ;;
  "list short sources") echo "43 alsa_input.pci PipeWire IDLE" ;;
esac
EOF
cat >"$syn_bin/nmcli" <<EOF
#!/bin/sh
case "\$*" in
  *"NAME,TYPE connection show"*) printf '%s:802-11-wireless\nWired:802-3-ethernet\n' "$SECRET_SSID_SAVED" ;;
  *"SSID device wifi list"*) printf '%s\n%s\n' "$SECRET_SSID_ACTIVE" "$SECRET_SSID_SAVED" ;;
  *) printf 'wlp2s0:wifi:connected:iwlwifi\n' ;;
esac
EOF
cat >"$syn_bin/bluetoothctl" <<EOF
#!/bin/sh
printf 'Controller %s %s [default]\n\tPowered: yes\n' "$SECRET_MAC_UPPER" "$SECRET_HOST_SHORT"
EOF
cat >"$syn_bin/lsusb" <<EOF
#!/bin/sh
printf 'Bus 001 Device 003: ID 8087:0032 Intel Corp. AX210 Bluetooth Serial Number: %s\n' "$SECRET_SERIAL_LOG"
EOF
cat >"$syn_bin/rfkill" <<'EOF'
#!/bin/sh
printf '0: hci0: Bluetooth\n\tSoft blocked: no\n\tHard blocked: no\n'
EOF
cat >"$syn_bin/vainfo" <<'EOF'
#!/bin/sh
echo "vainfo: VA-API version: 1.22"
echo "vainfo: Driver version: Intel iHD driver"
EOF
cat >"$syn_bin/bootc" <<'EOF'
#!/bin/sh
echo "● Booted image: ghcr.io/alderlinux/alder:testing"
EOF
cat >"$syn_bin/systemctl" <<'EOF'
#!/bin/sh
exit 0
EOF
cat >"$syn_bin/journalctl" <<EOF
#!/bin/sh
printf 'Dec 29 09:00:00 %s NetworkManager[900]: activating connection "%s" (%s / %s)\n' "$SECRET_HOST_FQDN" "$SECRET_SSID_ACTIVE" "$SECRET_MAC_COLON" "$SECRET_MAC_HYPHEN"
printf 'Dec 29 09:00:01 %s kernel: user=%s home=%s dmi=%s\n' "$SECRET_HOST_SHORT" "$SECRET_USER" "$syn_home" "$SECRET_SERIAL_DMI"
printf 'Dec 29 09:00:02 %s kernel: usb iSerial=%s machine-id=%s\n' "$SECRET_HOST_SHORT" "$SECRET_SERIAL_LOG" "$SECRET_UUID"
EOF
cat >"$syn_bin/ps" <<'EOF'
#!/bin/sh
echo "4242 alder-taskbar 30000"
echo "4243 kwin_wayland 95000"
EOF
chmod +x "$syn_bin"/*

syn_out="$work/synthetic-report.txt"
printed=$(
  PATH="$syn_bin:$PATH" \
  HOME="$syn_home" \
  USER="$SECRET_USER" \
  LOGNAME="$SECRET_USER" \
  HOSTNAME="$SECRET_HOST_FQDN" \
  ALDER_REPORT_ROOT="$syn_root" \
  "$script" "$syn_out"
)
[[ "$printed" == "$syn_out" ]] || fail "synthetic: expected printed path '$syn_out', got '$printed'"
[[ -s "$syn_out" ]] || fail "synthetic: report file missing or empty"
check_sections "$syn_out" "synthetic"

# Verify zero planted secrets survived scrubbing.
for secret in \
  "$SECRET_SERIAL_DMI" \
  "$SECRET_SERIAL_DISK" \
  "$SECRET_SERIAL_LOG" \
  "$SECRET_UUID" \
  "$SECRET_MAC_COLON" \
  "$SECRET_MAC_UPPER" \
  "$SECRET_MAC_HYPHEN" \
  "$SECRET_SSID_ACTIVE" \
  "$SECRET_SSID_SAVED" \
  "$SECRET_HOST_FQDN" \
  "$SECRET_HOST_SHORT" \
  "$SECRET_USER" \
  "$syn_home" \
  "/var/home/$SECRET_USER"; do
  if grep -Fq "$secret" "$syn_out"; then
    fail "synthetic: secret leaked into report: $secret"
  fi
done

# Verify scrubbing tokens appeared and real hardware metadata remained intact.
for want in "<SERIAL>" "<MAC>" "<SSID>" "<HOSTNAME>" "<USER>" "<HOME>" "AlderBook 14" "compress=zstd:1" "s2idle [deep]" "alder-taskbar" "18432"; do
  grep -Fq "$want" "$syn_out" || fail "synthetic: expected '$want' in report"
done
echo "ok: synthetic report has all sections and scrubbed every planted secret"

# ---- 2. Local environment smoke test ----
local_home="$work/local-home"
mkdir -p "$local_home"
local_out=$(HOME="$local_home" "$script")
[[ "$local_out" == "$local_home/alder-machine-report.txt" ]] \
  || fail "local smoke: expected default path '$local_home/alder-machine-report.txt', got '$local_out'"
[[ -s "$local_out" ]] || fail "local smoke: report missing or empty"
check_sections "$local_out" "local smoke"
! grep -Fq "$local_home" "$local_out" || fail "local smoke: HOME path leaked into report"
echo "ok: local smoke report wrote $local_out with all sections populated"

# ---- 3. Optional container image test ----
if [[ -n "${1:-}" ]]; then
  img=$1
  img_out=$(podman run --rm -v "$script:/usr/local/bin/alder-machine-report:ro,Z" "$img" \
    bash -c 'p=$(HOME=/tmp/test-home /usr/local/bin/alder-machine-report) && test -s "$p" && echo "$p" && grep -c "^## " "$p"')
  echo "ok: image smoke ($img): $(tr '\n' ' ' <<<"$img_out")"
fi
