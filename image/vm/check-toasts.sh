#!/usr/bin/env bash
# Taking a toast away from under the pointer must not take the notification service with it
# (#1452), and one click tells the app once. Runs against the running dev VM with its session up.
# A real pointer clicks a toast's button and its cross; then a toast is closed by its app, and
# another expires, while the pointer rests on a toast. After each the service is the same process.
#
# Positions are from the screen's bottom right corner, where toasts sit, at scale 1. A click that
# misses fails the check, because the signal it expects never comes.
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
fail() { echo "check-toasts: FAIL: $*" >&2; exit 1; }
vm() { "${SSH[@]}" "export XDG_RUNTIME_DIR=/run/user/\$(id -u); export DBUS_SESSION_BUS_ADDRESS=unix:path=\$XDG_RUNTIME_DIR/bus; $1"; }
bus() { vm "gdbus call --session -d org.freedesktop.Notifications -o /org/freedesktop/Notifications -m org.freedesktop.Notifications.$1"; }
pid() { vm 'systemctl --user show -p MainPID --value alder-notifyd'; }

# The screen's size, from the header of a screenshot.
shot=$OUT/check-toasts.png
"$VM_DIR/vmctl.sh" shot "$shot"
read -r W H < <(od -An -j16 -N8 -tu1 "$shot" | awk '{print $3*256+$4, $7*256+$8}')
[[ $W -gt 0 && $H -gt 0 ]] || fail "no screenshot to size the screen from"
pointer() { ALDER_W=$W ALDER_H=$H "$VM_DIR/click.sh" "$1" "$2" "${3:-left}" >/dev/null 2>&1; }
away() { pointer 200 200 move; }

# A restart takes down any toast already up; ours is then the bottom one.
vm 'systemctl --user restart alder-notifyd; sleep 3'
vm 'pkill -f "^gdbus monitor --session -d org.freedesktop.Notifications" || true'
vm 'nohup gdbus monitor --session -d org.freedesktop.Notifications >/tmp/toast-signals 2>&1 </dev/null &'
trap 'vm "pkill -f \"^gdbus monitor --session -d org.freedesktop.Notifications\" || true" || true' EXIT
service=$(pid)
[[ $service -gt 0 ]] || fail "alder-notifyd is not running"

# notify <timeout ms>: a toast with one wide button; prints its id.
notify() {
  bus "Notify check 0 '' 'Toast check' '' \"['ok', 'A button wide enough to be found']\" '{}' $1" \
    | sed -n 's/.*uint32 \([0-9]*\).*/\1/p'
}
# signals <name> <arguments>: how many times the service has emitted it.
signals() { vm "grep -cF \"Notifications.$1 ($2)\" /tmp/toast-signals || true"; }
same_service() {
  local now; now=$(pid)
  [[ $now == "$service" ]] || fail "$1: alder-notifyd was $service and is now ${now:-gone}"
}
once() { # once <what> <signal> <arguments>
  local n; n=$(signals "$2" "$3")
  [[ $n == 1 ]] || fail "$1: $2 ($3) was emitted $n times, not once"
}

away; id=$(notify 60000); sleep 2
pointer $((W - 227)) $((H - 85)); sleep 2
same_service "the toast's button"
once "the toast's button" ActionInvoked "uint32 $id, 'ok'"
once "the toast's button" NotificationClosed "uint32 $id, uint32 2"
echo "check-toasts: the button: one action, the same process"

away; id=$(notify 60000); sleep 2
pointer $((W - 30)) $((H - 116)); sleep 2
same_service "the toast's cross"
once "the toast's cross" NotificationClosed "uint32 $id, uint32 2"
[[ $(signals ActionInvoked "uint32 $id, 'ok'") == 0 ]] || fail "the toast's cross invoked an action"
echo "check-toasts: the cross: closed, no action, the same process"

away; id=$(notify 60000); sleep 2
pointer $((W - 300)) $((H - 110)) move; sleep 1
# A service that dies under this call answers nothing; the PID below says so.
bus "CloseNotification $id" >/dev/null 2>&1 || true
sleep 2
same_service "closed by its app under the pointer"
once "closed by its app under the pointer" NotificationClosed "uint32 $id, uint32 3"
echo "check-toasts: closed under the pointer: the same process"

# The older toast is the lower one. The newer one expires while the pointer rests on the older, so
# every card, the hovered one too, is drawn again.
away; id=$(notify 60000); short=$(notify 6000); sleep 2
pointer $((W - 300)) $((H - 110)) move; sleep 7
same_service "another toast expiring under the pointer"
once "another toast expiring under the pointer" NotificationClosed "uint32 $short, uint32 1"
bus "CloseNotification $id" >/dev/null 2>&1 || true
sleep 1
same_service "the last toast closing"
echo "check-toasts: an expiry under the pointer: the same process"
away
