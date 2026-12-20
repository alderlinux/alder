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
[ "$fail" = 0 ] && echo "ok: sshd is not enabled; no known network listener is enabled"
exit "$fail"
