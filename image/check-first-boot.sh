#!/usr/bin/env bash
# usage: check-first-boot.sh <image>
# A first boot on a slow computer must not end in emergency mode (#1479) or lose compressed swap
# (#1497): the hardware database is in /usr, so systemd-hwdb-update has nothing to build before
# systemd-udevd starts; a generator gives the partitions on /boot and /boot/efi 300 seconds to
# appear without invoking systemd-escape (#1495); and dev-zram0.device gets the same 300 s budget.
set -euo pipefail
img=${1:?usage: check-first-boot.sh <image>}
podman run --rm --network none "$img" bash -euc '
  fail() { echo "first-boot check: $*" >&2; exit 1; }
  [ -s /usr/lib/udev/hwdb.bin ] || fail "no /usr/lib/udev/hwdb.bin"
  [ ! -e /etc/udev/hwdb.bin ] || fail "/etc/udev/hwdb.bin is there: it wins over /usr and is rebuilt on a first boot"
  systemd-hwdb query usb:v1D6Bp0002 | grep -q ID_VENDOR_FROM_DATABASE || fail "the hardware database does not answer"
  g=/usr/lib/systemd/system-generators/alder-boot-mount-timeout
  [ -x $g ] || fail "no executable $g"
  # #1495: the generator must not spawn systemd-escape.
  if grep -vE "^[[:space:]]*#" "$g" | grep -q "systemd-escape"; then
    fail "$g must not invoke systemd-escape"
  fi
  d=$(mktemp -d)
  # Poison systemd-escape in PATH so any accidental subprocess invocation fails immediately.
  mkdir -p "$d/bin"
  printf "#!/bin/sh\necho unexpected systemd-escape call >&2\nexit 99\n" >"$d/bin/systemd-escape"
  chmod +x "$d/bin/systemd-escape"
  printf "%s\n" \
    "# comment" \
    "UUID=aaaa-1 / btrfs subvol=root,x-systemd.device-timeout=0 0 0" \
    "UUID=bbbb-2 /boot ext4 ro 1 2" \
    "UUID=CC33-44DD /boot/efi vfat umask=0077 0 2" \
    "UUID=eeee-5 /home btrfs subvol=home 0 0" >$d/fstab
  PATH="$d/bin:$PATH" SYSTEMD_FSTAB=$d/fstab $g $d/out
  got=$(cd $d/out && find . -name "*.conf" | sort)
  want=$(printf "./%s.d/40-alder-boot-mount-timeout.conf\n" \
    "$(/usr/bin/systemd-escape -p --suffix=device /dev/disk/by-uuid/bbbb-2)" \
    "$(/usr/bin/systemd-escape -p --suffix=device /dev/disk/by-uuid/CC33-44DD)" | sort)
  [ "$got" = "$want" ] || fail "drop-ins for the wrong devices: $got (want: $want)"
  grep -qx "JobRunningTimeoutSec=300s" $d/out/*bbbb*/*.conf || fail "no 300 s timeout"
  # Verify pure-shell escaping matches systemd-escape across PARTUUID, LABEL (with special chars),
  # PARTLABEL and raw /dev paths.
  printf "%s\n" \
    "PARTUUID=1234-abcd-5678 /boot ext4 ro 1 2" \
    "LABEL=\"EFI+Boot.1@host\" /boot/efi vfat umask=0077 0 2" \
    "PARTLABEL=boot:part_0 /boot ext4 ro 1 2" \
    "/dev/mapper/alder-boot /boot ext4 ro 1 2" >$d/fstab-esc
  PATH="$d/bin:$PATH" SYSTEMD_FSTAB=$d/fstab-esc $g $d/esc
  got_esc=$(cd $d/esc && find . -name "*.conf" | sort)
  want_esc=$(printf "./%s.d/40-alder-boot-mount-timeout.conf\n" \
    "$(/usr/bin/systemd-escape -p --suffix=device /dev/disk/by-partuuid/1234-abcd-5678)" \
    "$(/usr/bin/systemd-escape -p --suffix=device /dev/disk/by-label/EFI+Boot.1@host)" \
    "$(/usr/bin/systemd-escape -p --suffix=device /dev/disk/by-partlabel/boot:part_0)" \
    "$(/usr/bin/systemd-escape -p --suffix=device /dev/mapper/alder-boot)" | sort)
  [ "$got_esc" = "$want_esc" ] || fail "pure-shell escaping mismatch: $got_esc (want: $want_esc)"
  printf "%s\n" "UUID=bbbb-2 /boot ext4 x-systemd.device-timeout=5s 1 2" >$d/fstab
  PATH="$d/bin:$PATH" SYSTEMD_FSTAB=$d/fstab $g $d/own
  [ ! -e $d/own ] || fail "a timeout given in fstab must win"
  # #1497: dev-zram0.device gets the same 300 s timeout budget on slow first boots.
  z=/usr/lib/systemd/system/dev-zram0.device.d/10-alder-timeout.conf
  [ -f "$z" ] || fail "no $z drop-in for dev-zram0.device"
  grep -qxE "JobTimeoutSec=300s?" "$z" || fail "$z missing JobTimeoutSec=300"
  grep -qxE "JobRunningTimeoutSec=300s?" "$z" || fail "$z missing JobRunningTimeoutSec=300s"
'
echo "ok: the hardware database is built in, /boot and /boot/efi have 300 s without systemd-escape, and dev-zram0 has 300 s"
