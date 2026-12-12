#!/usr/bin/env bash
# Bring the dev VM to the image built from this checkout, the way a user is updated: build, serve
# it from the local registry, `bootc switch`, restart, and check the machine runs it.
#   refresh.sh [tag]      tag defaults to main-<short commit of this checkout>
# Run it from an up-to-date main checkout, so every lane tests what main ships. The VM keeps its
# /var and Home (it is an update, not a reinstall); /usr and the image's apps are replaced.
# One VM at a time: if a QEMU is running that is not the dev VM, or the dev VM is in use by
# another agent, say so first. This script stops nothing it did not start.
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
tag=${1:-main-$(git -C "$REPO" rev-parse --short HEAD)}
if pgrep -f '^qemu-system' >/dev/null && ! pgrep -f '^qemu-system-x86_64 -name alder-dev' >/dev/null; then
  echo "another QEMU is running; wait for it" >&2; exit 1
fi
"$VM_DIR/build.sh" "$tag"
# The registry the VM pulls from (127.0.0.1:5000 here, 10.0.2.2:5000 in the VM).
if ! curl -fs http://127.0.0.1:5000/v2/ >/dev/null; then
  docker start alder-dev-registry >/dev/null 2>&1 || docker run -d --name alder-dev-registry -p 127.0.0.1:5000:5000 registry:2 >/dev/null
  for _ in $(seq 1 20); do curl -fs http://127.0.0.1:5000/v2/ >/dev/null && break; sleep 1; done
fi
"$VM_DIR/vmctl.sh" push "$tag"
pgrep -f '^qemu-system-x86_64 -name alder-dev' >/dev/null || ALDER_DISPLAY=${ALDER_DISPLAY:-none} "$VM_DIR/vmctl.sh" start
"$VM_DIR/vmctl.sh" wait
before=$("${SSH[@]}" cat /proc/sys/kernel/random/boot_id)
"$VM_DIR/vmctl.sh" switch "$tag"
"$VM_DIR/vmctl.sh" sudo systemctl reboot || true
for _ in $(seq 1 120); do
  now=$("${SSH[@]}" cat /proc/sys/kernel/random/boot_id 2>/dev/null) && [ -n "$now" ] && [ "$now" != "$before" ] && break
  sleep 5
done
[ "${now:-$before}" != "$before" ] || { echo "the VM did not come back" >&2; exit 1; }
got=$("${SSH[@]}" sed -n 's/^ALDER_BUILD=//p' /usr/lib/alder-build)
[ "$got" = "$tag" ] || { echo "the VM runs build '$got', not '$tag'" >&2; exit 1; }
# A stale disk must not pass for current main: check the machine itself, not only the tag.
"${SSH[@]}" 'bash -s' <<'CHECK' || { echo "the VM does not look like current main" >&2; exit 1; }
set -u
bad=0
fail() { echo "STALE: $*" >&2; bad=1; }
command -v ghostty >/dev/null 2>&1 && fail "ghostty is installed"
ls /usr/share/applications 2>/dev/null | grep -qi ghostty && fail "a Ghostty desktop entry is present"
[ -x /usr/libexec/alder-backupd ] || fail "alder-backupd is missing"
[ -f /usr/lib/systemd/user/alder-backupd.service ] || fail "alder-backupd.service is missing"
if grep -rl 'org\.alder\.' /usr/lib/systemd/user /usr/share/dbus-1/services 2>/dev/null | grep -q .; then
  fail "units or bus files still name org.alder.* ($(grep -rl 'org\.alder\.' /usr/lib/systemd/user /usr/share/dbus-1/services | tr '\n' ' '))"
fi
grep -q 'dev\.alderlinux\.' /usr/lib/systemd/user/alder-launcher.service || fail "the shell units do not name dev.alderlinux.*"
exit $bad
CHECK
echo "dev VM runs $tag, and it is current main (no Ghostty, dev.alderlinux.* units, alder-backupd present)"
echo "When you are done: docker stop alder-dev-registry (the VM no longer needs it until the next refresh)."
