#!/usr/bin/env bash
# usage: check-first-boot.sh <image>
# A first boot on a slow computer must not end in emergency mode (#1479): the hardware database is
# in /usr, so systemd-hwdb-update has nothing to build before systemd-udevd starts, and a generator
# gives the partitions on /boot and /boot/efi 180 seconds to appear.
set -euo pipefail
img=${1:?usage: check-first-boot.sh <image>}
podman run --rm --network none "$img" bash -euc '
  fail() { echo "first-boot check: $*" >&2; exit 1; }
  [ -s /usr/lib/udev/hwdb.bin ] || fail "no /usr/lib/udev/hwdb.bin"
  [ ! -e /etc/udev/hwdb.bin ] || fail "/etc/udev/hwdb.bin is there: it wins over /usr and is rebuilt on a first boot"
  systemd-hwdb query usb:v1D6Bp0002 | grep -q ID_VENDOR_FROM_DATABASE || fail "the hardware database does not answer"
  g=/usr/lib/systemd/system-generators/alder-boot-device-timeout
  [ -x $g ] || fail "no executable $g"
  d=$(mktemp -d)
  printf "%s\n" \
    "# comment" \
    "UUID=aaaa-1 / btrfs subvol=root,x-systemd.device-timeout=0 0 0" \
    "UUID=bbbb-2 /boot ext4 ro 1 2" \
    "UUID=CC33-44DD /boot/efi vfat umask=0077 0 2" \
    "UUID=eeee-5 /home btrfs subvol=home 0 0" >$d/fstab
  SYSTEMD_FSTAB=$d/fstab $g $d/out
  got=$(cd $d/out && find . -name "*.conf" | sort)
  want=$(printf "./%s.d/40-alder-boot-device-timeout.conf\n" \
    "$(systemd-escape -p --suffix=device /dev/disk/by-uuid/bbbb-2)" \
    "$(systemd-escape -p --suffix=device /dev/disk/by-uuid/CC33-44DD)" | sort)
  [ "$got" = "$want" ] || fail "drop-ins for the wrong devices: $got"
  grep -qx "JobRunningTimeoutSec=180s" $d/out/*bbbb*/*.conf || fail "no 180 s timeout"
  printf "%s\n" "UUID=bbbb-2 /boot ext4 x-systemd.device-timeout=5s 1 2" >$d/fstab
  SYSTEMD_FSTAB=$d/fstab $g $d/own
  [ ! -e $d/own ] || fail "a timeout given in fstab must win"
'
echo "ok: the hardware database is built in, and /boot and /boot/efi have 180 s to appear"
