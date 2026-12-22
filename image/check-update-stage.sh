#!/usr/bin/env bash
# usage: check-update-stage.sh <release-image>   (issues 1312, 1361)
# The image updates its Flatpak apps by itself, under the same rules as the image updates.
# The image stages updates by itself and never restarts for one: the timer is enabled, Fedora's
# apply-and-reboot timer stays masked, and the session says when an update waits. Then the script
# the timer runs is run with stand-ins for busctl, bootc and skopeo, once for every reason it has
# not to download, and once with none.
set -euo pipefail
img=${1:?usage: check-update-stage.sh <image>}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail() { echo "update-stage check: $*" >&2; exit 1; }

enabled() { podman run --rm "$img" systemctl is-enabled "$1" 2>/dev/null || true; }
[[ $(enabled alder-update-stage.timer) == enabled ]] || fail "alder-update-stage.timer is not enabled"
[[ $(enabled alder-flatpak-update.timer) == enabled ]] || fail "alder-flatpak-update.timer is not enabled"
podman run --rm "$img" systemd-analyze verify /usr/lib/systemd/system/alder-flatpak-update.{service,timer} \
  || fail "the app update units do not verify"
[[ $(enabled bootc-fetch-apply-updates.timer) == masked ]] || fail "bootc-fetch-apply-updates.timer is not masked (it restarts the machine)"
podman run --rm "$img" sh -c 'grep -qx "Wants=alder-update-ready.path" /usr/lib/systemd/user/alder-workspace.target' \
  || fail "the session does not watch for a staged update"

cat > "$work/busctl" <<'STUB'
#!/bin/sh
case "$*" in
  *" State") echo "u ${STATE:-70}" ;;
  *" Metered") echo "u ${METERED:-4}" ;;
  *" OnBattery") echo "b ${BATTERY:-false}" ;;
  *" Percentage") echo "d ${LEVEL:-100}" ;;
esac
STUB
cat > "$work/bootc" <<'STUB'
#!/bin/sh
[ "$1" = upgrade ] && { echo UPGRADE; exit ${UPGRADE_EXIT:-0}; }
cat <<JSON
{"spec":{"image":{"image":"example.test/alder:stable","transport":"registry"${SIGNATURE-,\"signature\":\"containerPolicy\"}}},
 "status":{"rollback":{"image":{"imageDigest":"${PREVIOUS:-sha256:old}"}},"rollbackQueued":${QUEUED:-false}}}
JSON
STUB
cat > "$work/skopeo" <<'STUB'
#!/bin/sh
echo sha256:new
STUB
cat > "$work/flatpak" <<'STUB'
#!/bin/sh
echo "FLATPAK $*"; exit ${UPGRADE_EXIT:-0}
STUB
chmod +x "$work"/{busctl,bootc,skopeo,flatpak}

run() { # run <upgrade|skip|fail> <what> [VAR=value...]
  local want=$1 what=$2 out rc=0; shift 2
  local env=(); for kv in "$@"; do env+=(-e "$kv"); done
  out=$(podman run --rm -v "$work:/stubs:ro,Z" "${env[@]}" "$img" \
        bash -c 'PATH=/stubs:$PATH exec /usr/libexec/alder-update-stage' 2>&1) || rc=$?
  case $want in
    upgrade) [[ $rc == 0 && "$out" == UPGRADE ]] ;;
    skip)    [[ $rc == 0 && "$out" == "not staging: "* ]] ;;
    fail)    [[ $rc != 0 ]] ;;
  esac || fail "$what: expected $want, got exit $rc: $out"
  echo "ok: $what: $out"
}
run upgrade "an unmetered connection on mains power"
run upgrade "on battery at 40%" BATTERY=true LEVEL=40
run upgrade "a metered guess of no" METERED=4
run skip "no connection" STATE=20
run skip "a metered connection" METERED=1
run skip "a connection guessed metered" METERED=3
run skip "on battery at 39%" BATTERY=true LEVEL=39
run skip "an origin recorded without signature enforcement" SIGNATURE=
run skip "an origin marked insecure" 'SIGNATURE=,"signature":"insecure"'
run skip "a rollback waiting for a restart" QUEUED=true
run skip "the newest image is the one rolled back from" PREVIOUS=sha256:new
run fail "bootc refuses the image" UPGRADE_EXIT=1
apps() { # apps <update|skip|fail> <what> [VAR=value...]
  local want=$1 what=$2 out rc=0; shift 2
  local env=(); for kv in "$@"; do env+=(-e "$kv"); done
  out=$(podman run --rm -v "$work:/stubs:ro,Z" "${env[@]}" "$img" \
        bash -c 'PATH=/stubs:$PATH exec /usr/libexec/alder-flatpak-update' 2>&1) || rc=$?
  case $want in
    update) [[ $rc == 0 && "$out" == "FLATPAK update --system --noninteractive" ]] ;;
    skip)   [[ $rc == 0 && "$out" == "not updating apps: "* ]] ;;
    fail)   [[ $rc != 0 ]] ;;
  esac || fail "apps, $what: expected $want, got exit $rc: $out"
  echo "ok: apps, $what: $out"
}
apps update "an unmetered connection on mains power"
apps update "on battery at 40%" BATTERY=true LEVEL=40
apps skip "no connection" STATE=20
apps skip "a metered connection" METERED=1
apps skip "a connection guessed metered" METERED=3
apps skip "on battery at 39%" BATTERY=true LEVEL=39
apps fail "flatpak fails" UPGRADE_EXIT=1
echo "ok: updates are staged in the background and never restart the machine, and apps update under the same rules"
