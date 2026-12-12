#!/usr/bin/env bash
# usage: check-finalize-order.sh <image>
# The staged update is finalised at shutdown by ostree-finalize-staged.service, which must stop
# before /boot goes away: a drop-in orders it after boot.automount (#502). Checks the drop-in is in
# the image and that systemd, reading the image's units, applies it.
set -euo pipefail
img=${1:?usage: check-finalize-order.sh <image>}
podman run --rm "$img" bash -euc '
  fail() { echo "finalize-order check: $*" >&2; exit 1; }
  f=/usr/lib/systemd/system/ostree-finalize-staged.service.d/10-alder-boot-automount.conf
  test -f $f || fail "no drop-in $f"
  grep -qx "After=boot.automount" $f || fail "the drop-in does not order the finalize after boot.automount"
  grep -q "#502" $f || fail "the drop-in does not say why (#502)"
  cat=$(systemd-analyze cat-config systemd/system/ostree-finalize-staged.service 2>&1) || fail "systemd cannot read the unit: $cat"
  grep -qx "After=boot.automount" <<<"$cat" || fail "systemd does not see the drop-in: $cat"
  grep -q "^RequiresMountsFor=/sysroot /boot /etc" <<<"$cat" || fail "the stock unit changed (RequiresMountsFor): the drop-in may no longer be the whole fix"
'
echo "ok: ostree-finalize-staged is ordered after boot.automount, so it stops before /boot goes away"
