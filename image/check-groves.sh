#!/usr/bin/env bash
# usage: check-groves.sh <image>
# Groves is installed natively in the image (stage `groves` of the Containerfile): the program
# starts, links against what the image ships, and its desktop file, icon, metainfo and D-Bus service
# are in place so the launcher lists it with its icon. Podman's user socket is on by default.
# What needs a display (the window, the launcher) is checked on a real desktop, not here.
set -euo pipefail
img=${1:?usage: check-groves.sh <image>}
podman run --rm "$img" bash -euc '
  fail() { echo "groves check: $*" >&2; exit 1; }
  groves --version | head -1
  missing=$(ldd /usr/bin/groves | grep "not found" || true)
  test -z "$missing" || fail "groves has unresolved libraries: $missing"
  d=/usr/share/applications/dev.alderlinux.Groves.desktop
  test -f $d || fail "no desktop file"
  grep -q "^Exec=groves" $d || fail "desktop file does not run groves"
  grep -q "^NoDisplay=true" $d && fail "Groves is hidden from the launcher"
  grep -q "^Icon=dev.alderlinux.Groves$" $d || fail "desktop file names another icon"
  test -f /usr/share/icons/hicolor/scalable/apps/dev.alderlinux.Groves.svg || fail "no icon"
  test -f /usr/share/metainfo/dev.alderlinux.Groves.metainfo.xml || fail "no metainfo"
  grep -q "^Exec=/usr/bin/groves" /usr/share/dbus-1/services/dev.alderlinux.Groves.service || fail "D-Bus service does not name /usr/bin/groves"
  test -f /usr/share/dbus-1/interfaces/dev.alderlinux.Groves1.xml || fail "no D-Bus interface file"
  test -L /etc/systemd/user/sockets.target.wants/podman.socket || fail "podman.socket (user) is not enabled by default"
  command -v podman >/dev/null || fail "no podman"
  # Stats and limits (#150): cpu and cpuset are delegated to user sessions, and a new user gets
  # a subordinate ID range large enough for rootless containers.
  grep -q "^Delegate=.*\\bcpu\\b.*\\bcpuset\\b" /usr/lib/systemd/system/user@.service.d/10-alder-delegate.conf || fail "cpu and cpuset are not delegated to user sessions"
  for k in SUB_UID_COUNT SUB_GID_COUNT; do
    n=$(awk -v k=$k "\$1==k {print \$2}" /etc/login.defs); test "${n:-0}" -ge 65536 || fail "$k is ${n:-unset}, below 65536"
  done
  # The taskbar icon menu (#249): the desktop file actions run gapplication, which must exist.
  command -v gapplication >/dev/null || fail "no gapplication for the menu actions"
  grep -q "^Actions=NewGrove;UpdateAll;" $d || fail "desktop file has no New grove and Update all actions"
  grep -q "^Exec=gapplication action dev.alderlinux.Groves update-all" $d || fail "Update all does not run the update-all action"
  command -v code >/dev/null || fail "Groves finds no code on the PATH"
  test -x /usr/libexec/alder/groves-init || fail "no /usr/libexec/alder/groves-init"
  ! command -v flatpak-spawn >/dev/null || echo "note: flatpak-spawn present (not needed by Groves)"
  # The icon cache must be newer than the icon, or the launcher draws a blank.
  test /usr/share/icons/hicolor/icon-theme.cache -nt /usr/share/icons/hicolor/scalable/apps/dev.alderlinux.Groves.svg || fail "icon cache is older than the Groves icon"
  grep -aq "dev.alderlinux.Groves" /usr/share/icons/hicolor/icon-theme.cache || fail "icon cache does not list the Groves icon"
'
echo "ok: Groves is installed under /usr with its desktop file, icon, metainfo and D-Bus service; podman.socket is on by default"
