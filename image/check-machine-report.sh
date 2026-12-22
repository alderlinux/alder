#!/usr/bin/env bash
# usage: check-machine-report.sh <command that runs a shell in the booted dev VM...>   (issue 1355)
# Runs alder-machine-report as the signed-in user in the VM, with private values planted on the
# machine, and fails on an empty section, a part that crashed, a planted value that came through or
# a probe that did not reach the desk. The VM is put back as it was. image/vm/drill.sh runs it.
set -euo pipefail
[[ $# -gt 0 ]] || { echo "usage: check-machine-report.sh <ssh command...>" >&2; exit 2; }
remote=("$@")
"${remote[@]}" 'bash -s' <<'VM'
set -euo pipefail
su() { echo alder | sudo -S -p '' "$@"; }
export XDG_RUNTIME_DIR=/run/user/$(id -u)
was=$(hostnamectl --static)
grove=$HOME/Groves/plantedgrove
cleanup() {
  su hostnamectl set-hostname "$was" || true
  su nmcli connection delete "Planted Network 4821" >/dev/null 2>&1 || true
  rmdir "$grove" 2>/dev/null || true
}
trap cleanup EXIT
su hostnamectl set-hostname plantedhost-4821
su nmcli connection add type wifi ifname '*' con-name "Planted Network 4821" ssid "Planted Network 4821" >/dev/null
mkdir -p "$grove"
uuid=$(lsblk -n -o UUID | grep -m1 -E '^[0-9a-f-]{36}$')
mac=$(cat "$(ls /sys/class/net/e*/address | head -1)")
logger -p user.err -t report-probe "probe from plantedhost-4821 on Planted Network 4821 at $mac 10.77.66.55 fd00::77:66 uuid $uuid plantedgrove"
logger -p user.err -t report-probe "probe cannot open $HOME/planted private file.txt"
sync; journalctl --sync >/dev/null 2>&1 || true
alder-machine-report </dev/null
f=$HOME/alder-machine-report.txt
bad=0
say() { echo "machine report: $*" >&2; bad=1; }
for v in plantedhost "Planted Network" plantedgrove "$uuid" "$mac" 10.77.66.55 fd00::77:66 "planted private" "$HOME" /var/home/ "$(cat /etc/machine-id)"; do
  ! grep -qiF -- "$v" "$f" || say "a private value came through: $v"
done
grep -q 'report-probe: probe from <hostname> on <network> at <mac> <ip> <ip> uuid <uuid> <grove>' "$f" || say "the journal probe is not there, scrubbed"
awk '/^== .* ==$/ { if (name != "" && !body) print name; name = $0; body = 0; next } NF { body = 1 } END { if (!body) print name }' "$f" >/tmp/report-empty
[[ ! -s /tmp/report-empty ]] || say "empty section(s): $(paste -sd';' /tmp/report-empty)"
[[ $(grep -c '^== .* ==$' "$f") -ge 18 ]] || say "sections are missing"
! grep -q 'this part of the report failed' "$f" || say "$(grep 'this part of the report failed' "$f")"
# What only a booted desk answers: a probe that stopped working would otherwise read "could not tell".
for want in '^OpenGL renderer string: ' '^KWin blur: supported (true|false), loaded (true|false), strength 8' '^Output: .*mode now: [0-9]' \
            '^booted image digest: sha256:' '^alder-taskbar: RSS [0-9]' '^alder-terminal: .*GPU libraries' '^Secure Boot: (on|off)' \
            '^/var/home: |^/var/home is its own subvolume' '^default apps: [0-9]+ of' '^the kernel offers: ' '^- failed |^- no failed system units'; do
  grep -qE -- "$want" "$f" || say "the report has no line like: $want"
done
[[ $(stat -c %a "$f") == 600 ]] || say "the report is readable by others"
[[ $bad == 0 ]] || { sed 's/^/   | /' "$f"; exit 1; }
rm -f /tmp/report-empty
echo "ok: the machine report is complete and keeps the planted values out"
VM
