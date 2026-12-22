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
systemctl --user stop alder-notifyd.service 2>/dev/null || true
trap 'systemctl --user start alder-notifyd.service 2>/dev/null || true' EXIT
run() { # run <name> [systemd-run options]
  local u=logjournal-$1; shift
  systemd-run --user -q --unit="$u" "$@" /usr/libexec/alder-notifyd
  sleep 3; systemctl --user stop "$u.service" 2>/dev/null || true
}
lines() { # lines <name>: priority, message and the F_ fields, one line per record
  journalctl --user "_SYSTEMD_USER_UNIT=logjournal-$1.service" -t dev.alderlinux.Notifyd -o json --no-pager \
    | python3 -c 'import sys, json
for l in sys.stdin:
    j = json.loads(l)
    f = ",".join(f"{k}={v}" for k, v in sorted(j.items()) if k.startswith("F_"))
    print(j["PRIORITY"], j["MESSAGE"], f)'
}
run default; run warn -p Environment=ALDER_LOG=warn; run bad '-p' 'Environment=ALDER_LOG=nonsense=['
d=$(lines default); w=$(lines warn); b=$(lines bad)
echo "--- default"; echo "$d"; echo "--- ALDER_LOG=warn"; echo "$w"; echo "--- ALDER_LOG=nonsense=["; echo "$b"
grep -q '^5 logging started F_APP=dev.alderlinux.Notifyd,F_SINK=Journal$' <<<"$d" || fail "no 'logging started' at priority 5 (info) from the journal sink"
grep -q '^5 owns the bus name F_NAME=org.freedesktop.Notifications$' <<<"$d" || fail "no 'owns the bus name' with its field"
[ -z "$w" ] || fail "ALDER_LOG=warn still logs info lines"
grep -q '^4 ignoring an unusable log filter' <<<"$b" || fail "an unusable filter is not reported at warn (priority 4)"
echo "journal check ok"
REMOTE
