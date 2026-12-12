#!/usr/bin/env bash
# usage: check-backup.sh <image>
# The Home backup service (#569, #574) is in the image and wired to start by itself: the binary
# runs and links against what the image ships; the D-Bus service file names the one bus name the
# client and the service agree on and the unit that serves it; the session wants the unit that
# starts it while "back up when this drive is connected" is on, and that unit's condition reads
# the key Settings writes; and nothing was enabled by writing to /etc or /var at build time.
# What needs a session (a drive being attached, the notification) is checked in the dev VM.
#
# With `ALDER_CHECK_ROOT=<dir>` in the environment the file checks run on a directory instead (the
# binary and /etc checks are skipped): `ALDER_CHECK_ROOT=image/rootfs image/check-backup.sh -`.
set -euo pipefail
img=${1:?usage: check-backup.sh <image>}
checks='
  fail() { echo "backup check: $*" >&2; exit 1; }
  root=${ALDER_CHECK_ROOT:-}
  svc=$root/usr/share/dbus-1/services/dev.alderlinux.Backup1.service
  unit=$root/usr/lib/systemd/user/alder-backupd.service
  watch=$root/usr/lib/systemd/user/alder-backupd-watch.service
  target=$root/usr/lib/systemd/user/alder-workspace.target
  test -f $svc || fail "no D-Bus service file for dev.alderlinux.Backup1"
  grep -qx "Name=dev.alderlinux.Backup1" $svc || fail "D-Bus service file names another bus name"
  grep -qx "Exec=/usr/libexec/alder-backupd" $svc || fail "D-Bus service does not run /usr/libexec/alder-backupd"
  grep -qx "SystemdService=alder-backupd.service" $svc || fail "D-Bus service does not name the unit"
  test -f $unit || fail "no alder-backupd.service"
  grep -qx "BusName=dev.alderlinux.Backup1" $unit || fail "the unit serves another bus name"
  grep -qx "Type=dbus" $unit || fail "the unit is not Type=dbus"
  grep -qx "ExecStart=/usr/libexec/alder-backupd" $unit || fail "the unit does not run /usr/libexec/alder-backupd"
  ! grep -q "^\[Install\]" $unit || fail "the unit has an [Install] section: it starts on demand and via the watch unit only"
  test -f $watch || fail "no alder-backupd-watch.service"
  grep -q "^ExecCondition=.*when_connected.*alder/backup.toml" $watch || fail "the watch unit does not read when_connected from backup.toml"
  grep -q "^Wants=.*alder-backupd-watch.service" $target || fail "alder-workspace.target does not want the watch unit"
  ! grep -q "^\[Install\]" $watch || fail "the watch unit has an [Install] section"
  # The condition, run on the two states of the file: only an explicit true lets the unit start.
  cond=$(sed -n "s/^ExecCondition=\/usr\/bin\/grep //p" $watch | sed "s/ %E\/alder\/backup.toml$//")
  d=$(mktemp -d)
  for t in "when_connected = true:0" "when_connected=true:0" "when_connected = false:1" "# when_connected = true:1" "location.volume = 3:1"; do
    printf "%s\n" "${t%:*}" > $d/backup.toml
    rc=0; eval "grep $cond $d/backup.toml" || rc=$?
    test "$rc" = "${t##*:}" || fail "the watch condition gives $rc for [${t%:*}], expected ${t##*:}"
  done
  rm -f $d/backup.toml
  eval "grep $cond $d/backup.toml" && fail "the watch condition passes with no file"
  if [ -z "$root" ]; then
    test -x /usr/libexec/alder-backupd || fail "no /usr/libexec/alder-backupd"
    missing=$(ldd /usr/libexec/alder-backupd | grep "not found" || true)
    test -z "$missing" || fail "alder-backupd has unresolved libraries: $missing"
    if command -v systemd-analyze >/dev/null; then
      out=$(systemd-analyze verify --user "$unit" "$watch" 2>&1 || true)
      ! echo "$out" | grep -Ei "unknown (key|section)|failed to parse|invalid|bad (unit|setting)" || fail "systemd-analyze objects to the units: $out"
    fi
    for f in /etc /var; do
      ! find $f -name "*alder-backupd*" 2>/dev/null | grep -q . || fail "something named alder-backupd is under $f (nothing may be enabled there at build time)"
    done
  fi
'
if [ -n "${ALDER_CHECK_ROOT:-}" ]; then
  bash -euc "$checks"
else
  podman run --rm "$img" bash -euc "$checks"
fi
echo "ok: alder-backupd is in the image, bus-activated, and started with the session only while when_connected is true in backup.toml"
