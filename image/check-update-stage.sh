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
[[ $(enabled alder-update.timer) == enabled ]] || fail "alder-update.timer is not enabled"
[[ $(enabled alder-flatpak-update.timer) == enabled ]] || fail "alder-flatpak-update.timer is not enabled"
podman run --rm "$img" test -x /usr/libexec/alder-updated || fail "alder-updated binary is missing"
podman run --rm "$img" systemd-analyze verify \
  /usr/lib/systemd/system/alder-updated.service \
  /usr/lib/systemd/system/alder-update.{service,timer} \
  /usr/lib/systemd/system/alder-flatpak-update.{service,timer} \
  || fail "the update units do not verify"
[[ $(enabled bootc-fetch-apply-updates.timer) == masked ]] || fail "bootc-fetch-apply-updates.timer is not masked (it restarts the machine)"
podman run --rm "$img" sh -c 'grep -qx "Wants=alder-update-notify.service" /usr/lib/systemd/user/alder-workspace.target' \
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
case "$1" in
  list) [ -e /tmp/installed ] && cat /tmp/installed; exit 0 ;;
  preinstall)
    echo "FLATPAK $*"
    # As the real one without a remote: nothing is done, and it exits 0.
    [ -z "${FETCHES-}" ] || for r in $FETCHES; do echo "$r" >> /tmp/installed; done
    exit ${UPGRADE_EXIT:-0} ;;
esac
echo "FLATPAK $*"; exit ${UPGRADE_EXIT:-0}
STUB
cat > "$work/ostree" <<'STUB'
#!/bin/sh
echo "${RECORDED-}"
STUB
chmod +x "$work"/{busctl,bootc,skopeo,flatpak,ostree}
printf '[Flatpak Preinstall org.example.One]\nBranch=stable\n[Flatpak Preinstall org.example.Two]\nBranch=1\nIsRuntime=true\n' > "$work/test.preinstall"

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
# The first install of the default apps (#1432). `flatpak preinstall` exits 0 without a remote, so
# the script decides by what is installed; a failure is what makes the unit try again.
one=app/org.example.One/x86_64/stable two=runtime/org.example.Two/x86_64/1
mkdir "$work/empty"
first() { # first <exit> <pattern> <what> [VAR=value...]
  local want=$1 pattern=$2 what=$3 out rc=0; shift 3
  local env=(); for kv in "$@"; do env+=(-e "$kv"); done
  out=$(podman run --rm -v "$work:/stubs:ro,Z" -v "$work/empty:/usr/share/flatpak/preinstall.d:ro,Z" \
        -v "$work/test.preinstall:/etc/flatpak/preinstall.d/test.preinstall:ro,Z" "${env[@]}" "$img" \
        bash -c 'PATH=/stubs:$PATH; export STATE_DIRECTORY=/tmp
          for r in ${HAVE-}; do echo "$r" >> /tmp/installed; done
          /usr/libexec/alder-flatpak-preinstall; rc=$?
          [ -z "${AGAIN-}" ] || { echo AGAIN; /usr/libexec/alder-flatpak-preinstall; rc=$?; }
          exit $rc' 2>&1) || rc=$?
  [[ $rc == "$want" ]] && grep -qE "$pattern" <<<"$out" || fail "first install, $what: expected exit $want and /$pattern/, got exit $rc: $out"
  echo "ok: first install, $what: ${out//$'\n'/ | }"
}
first 75 "still missing.*$one $two" "flatpak does nothing and exits 0"
first 0 "the default apps are installed" "everything arrives" "FETCHES=org.example.One/x86_64/stable org.example.Two/x86_64/1"
first 75 "still missing.*$two" "one of two arrives" FETCHES=org.example.One/x86_64/stable
first 1 "FLATPAK preinstall" "flatpak fails part way" UPGRADE_EXIT=1
first 75 "not installing the default apps yet: there is no network" "no connection" STATE=20
first 75 "the connection is metered" "a metered connection" METERED=1
first 75 "on battery at 39%" "on battery" BATTERY=true LEVEL=39
first 0 "the default apps are installed" "one removed by the user stays removed" HAVE=org.example.Two/x86_64/1 "RECORDED=$one;$two;" METERED=1
first 0 "AGAIN$" "nothing runs again once done" "HAVE=org.example.One/x86_64/stable org.example.Two/x86_64/1" AGAIN=1
echo "ok: updates are staged in the background and never restart the machine, and apps update under the same rules"
