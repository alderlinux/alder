#!/usr/bin/env bash
# usage: check-idle-wakeups.sh <command that runs a shell in the booted dev VM...>   (issue 1459)
# How often each of Alder's desk processes wakes on a desk nobody touches: voluntary context
# switches of all its threads over 20 seconds. A process that polls costs a laptop its battery and
# nothing else shows it. image/vm/drill.sh runs it.
set -euo pipefail
[[ $# -gt 0 ]] || { echo "usage: check-idle-wakeups.sh <ssh command...>" >&2; exit 2; }
"$@" 'bash -s' <<'VM'
set -euo pipefail
# Wakes a second allowed. Polling followers woke 10 to 23 times a second; a quiet process is under 1.
# The wallpaper keeps one idle thread of the image decoder's (glycin's, not Alder's) that wakes twice
# a second, so it has its own limit. Welcome is not listed: its progress bar moves while apps arrive.
limits='alder-appearance=2 alder-launcher=2 alder-lockd=2 alder-notifyd=2 alder-quick-settings=2
  alder-screenshot=2 alder-taskbar=2 alder-terminal=2 alder-wallpaper=4'
secs=20
# "thread count" lines. Counted by thread: pool threads come and go, and a total would lose the
# ones that left.
switches() { for t in /proc/"$1"/task/*; do echo "${t##*/} $(awk '/^voluntary_ctxt_switches/{print $2}' "$t/status" 2>/dev/null)"; done; }
declare -A pid before
for l in $limits; do
  n=${l%=*}
  p=
  for d in /proc/[0-9]*; do
    exe=$({ tr '\0' '\n' <"$d/cmdline" | head -1; } 2>/dev/null || true)
    [[ ${exe##*/} != "$n" ]] || { p=${d#/proc/}; break; }
  done
  [[ -n $p ]] || { echo "idle wake-ups: $n is not running" >&2; exit 1; }
  pid[$n]=$p
  before[$n]=$(switches "$p")
done
sleep $secs
bad=0
for l in $limits; do
  n=${l%=*} max=${l#*=}
  d=$(awk 'NR==FNR{a[$1]=$2;next} {n+=$2-a[$1]} END{print n+0}' <(echo "${before[$n]}") <(switches "${pid[$n]}"))
  rate=$(awk -v d=$d -v s=$secs 'BEGIN{printf "%.1f", d/s}')
  echo "$n woke $rate times a second (limit $max)"
  (( d <= max * secs )) || { echo "idle wake-ups: $n woke $rate times a second on an idle desk; the limit is $max" >&2; bad=1; }
done
exit $bad
VM
