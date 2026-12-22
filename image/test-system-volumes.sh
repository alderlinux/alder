#!/usr/bin/env bash
# usage: test-system-volumes.sh
# alder-hide-system-volumes over a made-up encrypted install (#1477): a LUKS root, /boot, a
# two-disk Btrfs, and beside them a Windows partition and a USB stick that must stay visible.
set -euo pipefail
cd "$(dirname "$0")"
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
mkdir -p "$t/bin" "$t/dev" "$t/sys/fs/btrfs/u/devices"
for d in dm-0 nvme0n1 nvme0n1p2 nvme0n1p3 nvme0n1p4 sda1 sdb1; do
  mkdir -p "$t/sys/class/block/$d/slaves"
  touch "$t/dev/$d"
done
ln -s ../../nvme0n1p3 "$t/sys/class/block/dm-0/slaves/nvme0n1p3"
touch "$t/sys/fs/btrfs/u/devices/dm-0" "$t/sys/fs/btrfs/u/devices/sda1"

cat >"$t/bin/findmnt" <<'F'
#!/bin/sh
case $4 in
  /sysroot | /var) echo /dev/dm-0 ;;
  /boot) echo /dev/nvme0n1p2 ;;
  /) echo composefs ;;
  *) exit 1 ;;
esac
F
printf '#!/bin/sh\necho "$@" >>"%s/udevadm"\n' "$t" >"$t/bin/udevadm"
chmod +x "$t"/bin/*

PATH="$t/bin:$PATH" ALDER_SYSFS="$t/sys" ALDER_RULES="$t/run/rules" \
  sh rootfs/usr/libexec/alder-hide-system-volumes

got=$(sed 's/.*KERNEL=="\([^"]*\)".*/\1/' "$t/run/rules" | sort | tr '\n' ' ')
want="dm-0 nvme0n1p2 nvme0n1p3 sda1 "
[ "$got" = "$want" ] || { echo "hidden: $got; expected: $want"; exit 1; }
[ "$(grep -c 'trigger --action=change' "$t/udevadm")" = 4 ] || { echo "not every device re-read"; exit 1; }
echo "ok: the system's volumes are hidden, the stick and the other partitions are not"
