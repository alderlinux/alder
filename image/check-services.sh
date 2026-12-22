#!/usr/bin/env bash
# usage: check-services.sh <release-image>
# The release image listens on no network port by default (#1248): sshd is not enabled, and no
# enabled socket unit or enabled service is one of the known network listeners (avahi-daemon is
# tracked separately and only listed). Run against the
# image built from image/Containerfile (target: release). Anything else it prints is for a human.
set -euo pipefail
img=${1:?usage: check-services.sh <image>}
fail=0
# `systemctl is-enabled` prints enabled|disabled|static|... and exits non-zero unless enabled.
state=$(podman run --rm "$img" systemctl is-enabled sshd.service 2>/dev/null || true)
[ "$state" = enabled ] && { echo "sshd.service is enabled in the release image"; fail=1; }
echo "sshd.service: ${state:-not-found}"
# Enabled unit files, system scope: socket units and well-known network daemons.
units=$(podman run --rm "$img" systemctl list-unit-files --state=enabled --no-legend --no-pager)
echo "$units" | awk '{print $1}' | grep -E '\.socket$' | sed 's/^/enabled socket: /' || true
bad=$(echo "$units" | awk '{print $1}' | grep -E '^(sshd|sshd-keygen|telnet|vsftpd|cockpit|smb|nmb|httpd|nginx|rpcbind|nfs-server|libvirtd|ssh)(\.service|\.socket|@)' || true)
[ -n "$bad" ] && { echo "network listener enabled by default:"; echo "$bad"; fail=1; }
# One secret store (#1357): gnome-keyring answers org.freedesktop.secrets, the sign-in password
# unlocks it, KWallet's daemon stays off, and the Flatpak apps are told to use it.
if podman run --rm "$img" bash -euc '
  f=$(grep -l "^Name=org.freedesktop.secrets$" /usr/share/dbus-1/services/*.service)
  test "$f" = /usr/share/dbus-1/services/org.freedesktop.secrets.service
  grep -q "^Exec=/usr/bin/gnome-keyring-daemon " "$f"
  grep -q "pam_gnome_keyring.so auto_start" /usr/lib/pam.d/plasmalogin
  test -f /usr/lib64/security/pam_gnome_keyring.so
  ! test -e /usr/lib64/security/pam_kwallet5.so
  test "$(kreadconfig6 --file /etc/xdg/kwalletrc --group KSecretD --key Enabled)" = false
  test "$(kreadconfig6 --file /etc/xdg/kwalletrc --group org.freedesktop.secrets --key apiEnabled)" = false
  grep -qx "Wants=alder-keyring.service" /usr/lib/systemd/user/alder-workspace.target
  XDG_RUNTIME_DIR=/tmp systemd-analyze verify --user /usr/lib/systemd/user/alder-keyring.service >/dev/null
  grep -qx "org.freedesktop.impl.portal.Secret=gnome-keyring" /usr/share/xdg-desktop-portal/alder-portals.conf
  systemd-tmpfiles --create /usr/lib/tmpfiles.d/alder-flatpak-overrides.conf
  grep -qx "XDG_CURRENT_DESKTOP=Alder:GNOME" /var/lib/flatpak/overrides/global
'; then echo "ok: one secret store (gnome-keyring), unlocked at sign-in"; else echo "the secret store is not wired as #1357 says"; fail=1; fi
[ "$fail" = 0 ] && echo "ok: sshd is not enabled; no known network listener is enabled"
exit "$fail"
