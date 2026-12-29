#!/usr/bin/env bash
# alder-log's journal path, seen working in the running dev VM (#605): the journal identifier is the
# app id, `info` is priority 5, `warn` 4, fields arrive as F_<NAME>, ALDER_LOG=warn drops the info
# lines and a bad filter is reported once at warn. Uses alder-notifyd, the binary that calls
# alder_log::init, started as a transient user unit while its own service is stopped.
#   check-journal.sh            (a VM must be running: vmctl.sh start)
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
ID=dev.alderlinux.Notifyd
"${SSH[@]}" 'bash -s' <<'REMOTE'
set -euo pipefail
export XDG_RUNTIME_DIR=/run/user/$(id -u)
for _ in $(seq 1 60); do
  case $(systemctl --user is-system-running 2>/dev/null) in running|degraded) break ;; esac; sleep 2
done
fail() { echo "journal check FAILED: $*" >&2; exit 1; }
run_id=$$
wait_secs=${JOURNAL_WAIT_SECS:-20}
max_polls=$((wait_secs * 2))
systemctl --user stop alder-notifyd.service 2>/dev/null || true
cleanup() {
  for n in default warn bad; do
    systemctl --user stop "logjournal-${run_id}-${n}.service" 2>/dev/null || true
  done
  systemctl --user start alder-notifyd.service 2>/dev/null || true
}
trap cleanup EXIT

unit_name() { echo "logjournal-${run_id}-$1"; }
lines() { # lines <name>: priority, message and the F_ fields, one line per record
  local u; u=$(unit_name "$1")
  journalctl --user "_SYSTEMD_USER_UNIT=${u}.service" -t dev.alderlinux.Notifyd -o json --no-pager \
    | python3 -c 'import sys, json
for l in sys.stdin:
    j = json.loads(l)
    f = ",".join(f"{k}={v}" for k, v in sorted(j.items()) if k.startswith("F_"))
    print(j["PRIORITY"], j["MESSAGE"], f)'
}
stop_unit() {
  local u; u=$(unit_name "$1")
  systemctl --user stop "${u}.service" 2>/dev/null || true
}
# Wait up to wait_secs for a transient unit to log all required patterns (#1476), rather than
# sleeping a fixed 3 s (which flakes on a loaded machine).
run_until_logged() { # run_until_logged <name> <grep-pattern-1> [grep-pattern-2] -- [systemd-run options...]
  local name=$1; shift
  local patterns=()
  while [ $# -gt 0 ] && [ "$1" != -- ]; do
    patterns+=("$1"); shift
  done
  [ "${1:-}" = -- ] && shift
  local u; u=$(unit_name "$name")
  systemd-run --user -q --unit="$u" "$@" /usr/libexec/alder-notifyd
  local i out ok pat
  for ((i = 0; i < max_polls; i++)); do
    out=$(lines "$name")
    ok=1
    for pat in "${patterns[@]}"; do
      grep -q "$pat" <<<"$out" || { ok=0; break; }
    done
    [ "$ok" = 1 ] && break
    sleep 0.5
  done
  stop_unit "$name"
}
# For ALDER_LOG=warn (which must emit zero info lines), confirm the transient unit is active AND
# its process actually acquired org.freedesktop.Notifications (strictly after alder_log::init)
# before stopping it, so a slow or broken start cannot pass vacuously (#1476).
run_warn() {
  local u; u=$(unit_name warn)
  systemd-run --user -q --unit="$u" -p Environment=ALDER_LOG=warn /usr/libexec/alder-notifyd
  local i pid owner_pid started=0
  for ((i = 0; i < max_polls; i++)); do
    if systemctl --user is-active --quiet "${u}.service"; then
      pid=$(systemctl --user show -p MainPID --value "${u}.service" 2>/dev/null || echo 0)
      owner_pid=$(busctl --user status org.freedesktop.Notifications 2>/dev/null | sed -n 's/^PID=//p' || true)
      if [[ "$pid" =~ ^[1-9][0-9]*$ && "$owner_pid" == "$pid" ]]; then
        started=1
        break
      fi
    fi
    sleep 0.5
  done
  # Brief settle so any unexpected info record flushes to the journal before stop.
  [ "$started" = 1 ] && sleep 0.5
  stop_unit warn
  [ "$started" = 1 ] || fail "ALDER_LOG=warn unit did not start and own org.freedesktop.Notifications within ${wait_secs}s"
}

run_until_logged default \
  '^5 logging started F_APP=dev.alderlinux.Notifyd,F_SINK=Journal$' \
  '^5 owns the bus name F_NAME=org.freedesktop.Notifications$' --
run_warn
run_until_logged bad \
  '^4 ignoring an unusable log filter' -- -p 'Environment=ALDER_LOG=nonsense=['

d=$(lines default); w=$(lines warn); b=$(lines bad)
echo "--- default"; echo "$d"; echo "--- ALDER_LOG=warn"; echo "$w"; echo "--- ALDER_LOG=nonsense=["; echo "$b"
grep -q '^5 logging started F_APP=dev.alderlinux.Notifyd,F_SINK=Journal$' <<<"$d" || fail "no 'logging started' at priority 5 (info) from the journal sink"
grep -q '^5 owns the bus name F_NAME=org.freedesktop.Notifications$' <<<"$d" || fail "no 'owns the bus name' with its field"
[ -z "$w" ] || fail "ALDER_LOG=warn still logs info lines"
grep -q '^4 ignoring an unusable log filter' <<<"$b" || fail "an unusable filter is not reported at warn (priority 4)"
echo "journal check ok"
REMOTE
