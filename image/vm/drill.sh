#!/usr/bin/env bash
# Phase 0 A -> B -> A drill for the Alder dev image. After it (step 6, #1352) a newer image whose
# desk never starts is published, and A is chosen in the boot menu with QEMU key presses.
# Needs: dev images localhost:5000/alder:{a,b} in rootless podman (build.sh a; build.sh b, with a
# change between them), a registry on 127.0.0.1:5000 (docker container alder-dev-registry), QEMU
# with KVM and OVMF. SKIP_INSTALL=1 reuses the disk in $ALDER_OUT.
# A_TAG and B_TAG name the two images (default a and b); FILESYSTEM defaults to btrfs, the layout
# the owner decided on (#253, #256).
set -euo pipefail
A=${A_TAG:-a}; B=${B_TAG:-b}; FILESYSTEM=${FILESYSTEM:-btrfs}
# zstd compression for btrfs comes from a kernel argument: bootc install does not set mount options.
KARGS=; [[ "$FILESYSTEM" == btrfs ]] && KARGS="--karg=rootflags=compress=zstd:1"
# Every expectation below is fatal; that is the point of the drill. DRILL_SABOTAGE=<name> breaks
# one thing on purpose so the matching assertion can be seen to fail (the CI "control" input):
#   no-upgrade    never publish B: the machine must still run A, "expected B" fails
#   lose-home     delete the marker in /var/home before the upgrade: "did not survive" fails
#   lose-apps     delete a preinstalled app's desktop file before the upgrade: apps_present fails
#   no-rollback   skip bootc rollback: "expected A" fails
#   esp-over-boot mount the EFI partition over /boot before the restart (the original fault):
#                 the /boot check fails
#   break-session make the taskbar unit unable to start (a user drop-in) before the first
#                 session check: "the session did not come up" fails
#   no-firewall   stop firewalld before the probe: "the firewall" fails (#1257)
#   no-sig-policy the VM is not told to require a signature from the drill's registry: "the
#                 unsigned image was not refused" fails (#1312)
#   bad-home-label never restore the home's SELinux labels after spoiling them: the wallet
#                 directory check fails (#1274)
#   lose-secret   delete the keyring between the two password sign-ins: "the stored secret did
#                 not survive" fails (#1357)
#   no-menu-pick  leave the boot menu alone when the previous system is to be chosen: the broken
#                 image starts again, "expected A" fails (#1352)
# DRILL_SELFTEST=1 only runs the checks on canned journal text and exits (no VM).
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
log() { printf '[drill %(%H:%M:%S)T] %s\n' -1 "$*"; }
vm_sudo() { "${SSH[@]}" "echo alder | sudo -S -p '' $*"; }

wait_ssh() {
  for _ in $(seq 1 120); do
    if "${SSH[@]}" true 2>/dev/null; then return 0; fi
    sleep 5
  done
  log "VM did not come up on SSH"; return 1
}
boot_id() { "${SSH[@]}" cat /proc/sys/kernel/random/boot_id 2>/dev/null; }
nap() { sleep "$1"; }
# The machine is up on a different boot than `before`: the old system has gone down and a new one
# answers. Waiting for "ssh answers" is not enough: a machine that is still shutting down (the
# staged deployment is finalised at the very end of shutdown) answers ssh too, and would be judged
# as if it had rebooted without the update (#502).
await_new_boot() { # await_new_boot <boot id before the reboot>
  local before=$1 id
  [[ -n "$before" ]] || { log "no boot id to compare with"; return 1; }
  for _ in $(seq 1 "${BOOT_TRIES:-180}"); do
    id=$(boot_id) || id=
    if [[ -n "$id" && "$id" != "$before" ]]; then return 0; fi
    nap 5
  done
  log "VM did not come back on a new boot"; return 1
}
reboot_vm() {
  local before; before=$(boot_id) || before=
  vm_sudo systemctl reboot || true   # ssh is cut as the machine goes down
  await_new_boot "$before" || exit 1
}
build_marker() { "${SSH[@]}" cat /usr/lib/alder-build; }
fail() { log "FAIL: $*"; exit 1; }
# What the previous boot did at shutdown, for the day a staged update is not there after the
# reboot (#502): the finalize unit's journal, the whole journal saved beside the other logs, and
# what the boot loader was given. Printed, not judged.
boot_evidence() {
  log "   evidence from the previous boot (the full journal is in previous-boot-journal.log):"
  vm_sudo journalctl -b -1 --no-pager -o short-precise >"$OUT/previous-boot-journal.log" 2>&1 || true
  vm_sudo journalctl -b -1 -u ostree-finalize-staged -u ostree-finalize-staged-hold --no-pager -o short-precise 2>&1 | tail -25 | sed 's/^/   | /'
  "${SSH[@]}" 'echo "- ostree admin status:"; ostree admin status 2>&1; echo "- /boot/loader/entries:"; ls -l /boot/loader/entries 2>&1; echo "- /run/ostree:"; ls -la /run/ostree 2>&1; echo "- findmnt /boot:"; findmnt /boot 2>&1' | sed 's/^/   | /'
}
expect_build() { # expect_build <tag> <what>
  local got; got=$("${SSH[@]}" grep '^ALDER_BUILD=' /usr/lib/alder-build)
  if [[ "$got" != "ALDER_BUILD=$1" ]]; then boot_evidence; fail "$2: expected ALDER_BUILD=$1, the machine runs $got"; fi
  [[ "$("${SSH[@]}" cat /var/home/alder/drill-marker 2>/dev/null)" == drill-home-survives ]] \
    || fail "$2: the file in /var/home did not survive"
}
sabotage() { [[ "${DRILL_SABOTAGE:-}" == "$1" ]]; }
# The journal of the unit that finalises a staged deployment at shutdown, judged. Reads stdin.
finalize_verdict() {
  local j; j=$(cat)
  grep -q 'ostree-finalize-staged.service: Deactivated successfully' <<<"$j" \
    || { echo "ostree-finalize-staged did not succeed at shutdown"; return 1; }
  if grep -qiE 'Remounting /boot|Failed to start ostree-finalize-staged|ostree-finalize-staged.service: Failed' <<<"$j"; then
    echo "ostree-finalize-staged complained about /boot or failed"; return 1
  fi
}
# /boot must be a directory of the root filesystem. systemd-gpt-auto-generator, unmasked, can put
# the EFI partition (vfat) over it. Reads `findmnt -no FSTYPE,SOURCE /boot` text on stdin.
boot_verdict() {
  local f; f=$(cat)
  if grep -qiE 'vfat|fat32' <<<"$f"; then echo "/boot is the EFI partition: $f"; return 1; fi
}
check_boot() { # check_boot <when>; judges every mount stacked on /boot
  local f v; # Reading /boot first wakes an automount (what gpt-auto sets up) so the check sees what a program sees.
  f=$("${SSH[@]}" 'ls /boot >/dev/null; findmnt -no FSTYPE,SOURCE /boot' | paste -sd';')
  log "   $1: /boot is: $f"
  v=$(tr ';' '\n' <<<"$f" | boot_verdict) || fail "$1: $v"
}
# What gpt-auto did on this boot: the evidence, not an assertion.
gpt_auto_evidence() {
  "${SSH[@]}" 'ls -l /etc/systemd/system-generators/ 2>&1; echo "- generated mount units:"; ls /run/systemd/generator/*.mount /run/systemd/generator.early/*.mount 2>&1; echo "- gpt-auto log:"; journalctl -b -o cat --no-pager | grep -i "gpt-auto" | head; echo "- mounts on /boot, /efi:"; grep -E " /(boot|efi)( |/)" /proc/self/mountinfo; echo "- automounts:"; systemctl list-units --all --no-legend "*.automount" 2>&1; ls /run/systemd/generator* | grep -E "boot|efi"; echo "- boot/efi units:"; systemctl list-units --all --no-legend "boot.mount" "efi.mount" "boot-efi.mount" 2>&1; echo "- LoaderDevicePartUUID:"; ls /sys/firmware/efi/efivars/ 2>/dev/null | grep -i LoaderDevicePart || echo none' | sed 's/^/   /'
}
# The session after login (#156). The dev image signs the user in by itself, so a booted machine
# should have KWin, the Alder shell and the taskbar running in the user's systemd instance.
# session_probe prints key=value lines read from the VM; session_verdict judges them (stdin).
# plasma-kscreen-osd.service fails in the CI VM on a healthy boot (#1256); it is listed as known_failed, not judged.
# What the resident Terminal may hold before the first F12 (#1295), in kB of PSS. Measured at about
# 16000 kB; the renderer's GPU stack is loaded only when a window is first shown.
TERMINAL_IDLE_PSS_KB=61440
SESSION_UNITS="alder-launcher alder-notifyd alder-quick-settings alder-lockd alder-screenshot alder-appearance alder-wallpaper alder-terminal"
session_probe() {
  "${SSH[@]}" 'export XDG_RUNTIME_DIR=/run/user/$(id -u); u="systemctl --user"
    echo "kwin=$($u is-active plasma-kwin_wayland.service)"
    echo "workspace=$($u is-active alder-workspace.target)"
    echo "taskbar=$($u is-active alder-taskbar.service)"
    echo "taskbar_restarts=$($u show -p NRestarts --value alder-taskbar.service)"
    echo "taskbar_process=$(pgrep -c -x alder-taskbar)"
    echo "kwin_process=$(pgrep -c -x kwin_wayland)"
    echo "plasmashell_process=$(pgrep -c -x plasmashell)"
    for n in '"$SESSION_UNITS"'; do echo "unit_$n=$($u is-active $n.service)"; done
    echo "f12_registered=$(gdbus call --session --dest org.kde.kglobalaccel --object-path /kglobalaccel --method org.kde.KGlobalAccel.allComponents | grep -c /component/alder_terminal)"
    echo "screenshot_keys=$(gdbus call --session --dest org.kde.kglobalaccel --object-path /kglobalaccel --method org.kde.KGlobalAccel.allComponents | grep -c /component/alder_screenshot)"
    echo "terminal_pss_kb=$(sed -n "s/^Pss: *\([0-9]*\) kB/\1/p" /proc/$($u show -p MainPID --value alder-terminal.service)/smaps_rollup)"
    echo "failed=$($u --failed --no-legend --plain | awk "{print \$1}" | grep -E "^(alder-|plasma-|graphical-session)" | grep -v "^plasma-kscreen-osd" | paste -sd" ")"
    echo "known_failed=$($u --failed --no-legend --plain | awk "{print \$1}" | grep "^plasma-kscreen-osd" | paste -sd" ")"' 2>/dev/null
}
session_verdict() { # reads session_probe's text; prints every problem, fails if there is one
  local t k v bad=0 f; t=$(cat)
  get() { sed -n "s/^$1=//p" <<<"$t" | head -1; }
  need() { [[ "$(get "$1")" == "$2" ]] || { echo "$3 (got '$(get "$1")')"; bad=1; }; }
  need kwin active "KWin (plasma-kwin_wayland.service) is not active"
  need workspace active "alder-workspace.target is not active"
  need taskbar active "the taskbar (alder-taskbar.service) is not active"
  [[ "$(get taskbar_process)" =~ ^[1-9] ]] || { echo "no alder-taskbar process is running (got '$(get taskbar_process)')"; bad=1; }
  [[ "$(get kwin_process)" =~ ^[1-9] ]] || { echo "no kwin_wayland process is running (got '$(get kwin_process)')"; bad=1; }
  [[ "$(get plasmashell_process)" == 0 ]] || { echo "plasmashell is running; Alder never starts it (got '$(get plasmashell_process)')"; bad=1; }
  for k in $SESSION_UNITS; do need "unit_$k" active "$k.service is not active"; done
  # F12 from a fresh session (#1201): nobody opened Terminal, yet KWin already has its key.
  [[ "$(get f12_registered)" =~ ^[1-9] ]] || { echo "the quick terminal's key (F12) is not registered with KWin in a fresh session (got '$(get f12_registered)')"; bad=1; }
  [[ "$(get screenshot_keys)" =~ ^[1-9] ]] || { echo "the screenshot keys (Print, Alt+Print) are not registered with KWin in a fresh session (got '$(get screenshot_keys)')"; bad=1; }
  # Valid only on a boot where nobody has opened the quick terminal yet.
  k=$(get terminal_pss_kb)
  [[ "$k" =~ ^[1-9][0-9]*$ && $k -le $TERMINAL_IDLE_PSS_KB ]] || { echo "the idle resident Terminal is over its budget of $TERMINAL_IDLE_PSS_KB kB PSS (got '$k' kB)"; bad=1; }
  f=$(get failed); [[ -z "$f" ]] || { echo "failed user units: $f"; bad=1; }
  return $bad
}
# Wait for the session to come up and be steady (two good probes in a row with the taskbar not
# restarted in between), keep a screenshot, and fail with the verdict and the units' state if it
# does not within about five minutes.
check_session() { # check_session <when> <file tag>
  local when=$1 tag=$2 out prev= cur v ok=0
  for _ in $(seq 1 "${SESSION_TRIES:-60}"); do
    out=$(session_probe) || out=
    if v=$(session_verdict <<<"$out"); then
      cur=$(sed -n 's/^taskbar_restarts=//p' <<<"$out")
      if [[ "$prev" == "$cur" ]]; then ok=1; break; fi
      prev=$cur
    else prev=; fi
    nap 5
  done
  echo "screendump $OUT/session-$tag.png -f png" | socat - UNIX-CONNECT:"$OUT/monitor.sock" >/dev/null 2>&1 || true
  sleep 1
  if [[ $ok != 1 ]]; then
    echo "$out" | sed 's/^/   | /'
    "${SSH[@]}" 'export XDG_RUNTIME_DIR=/run/user/$(id -u); systemctl --user --no-pager --failed; systemctl --user --no-pager status alder-taskbar.service plasma-kwin_wayland.service | head -40; journalctl --user -b --no-pager -n 40' 2>&1 | sed 's/^/   | /' || true
    fail "$when: the session did not come up: $(session_verdict <<<"$out" | paste -sd';')"
  fi
  log "   $when: known failed, not judged: $(sed -n 's/^known_failed=//p' <<<"$out")"
  log "   $when: the session is up (KWin, the shell units and the taskbar; screenshot session-$tag.png)"
}

# F12 from a fresh sign-in opens the quick terminal on the first press (#1201, #1295): one real key
# press through QEMU, then the resident Terminal must have started a shell. Pressed again to hide.
f12() { echo "sendkey f12" | socat - UNIX-CONNECT:"$OUT/monitor.sock" >/dev/null; }
terminal_probe() { # prints the resident Terminal's child processes (its shells) and its PSS
  "${SSH[@]}" 'export XDG_RUNTIME_DIR=/run/user/$(id -u); p=$(systemctl --user show -p MainPID --value alder-terminal.service)
    echo "shells=$(pgrep -c -P $p)"; grep -E "^(Rss|Pss|Private_Dirty):" /proc/$p/smaps_rollup' 2>/dev/null
}
check_f12() { # check_f12 <when>
  local out
  out=$(terminal_probe) || out=
  log "   $1: idle before F12: $(paste -sd' ' <<<"$out")"
  grep -qx 'shells=0' <<<"$out" || fail "$1: the resident Terminal already runs a shell before F12"
  f12
  for _ in $(seq 1 30); do
    nap 2; out=$(terminal_probe) || out=
    if grep -qE '^shells=[1-9]' <<<"$out"; then break; fi
  done
  nap 5
  echo "screendump $OUT/f12.png -f png" | socat - UNIX-CONNECT:"$OUT/monitor.sock" >/dev/null 2>&1 || true
  grep -qE '^shells=[1-9]' <<<"$out" || fail "$1: one press of F12 did not open the quick terminal"
  log "   $1: one press of F12 opened the quick terminal (screenshot f12.png): $(terminal_probe | paste -sd' ')"
  f12
}

# The lock screen takes the first Enter (#1426). Locked, left until the card has gone down again
# (10 s, which stops PAM), woken, and the password typed with real key presses and one Enter.
locked_hint() { "${SSH[@]}" "loginctl show-session $1 -p LockedHint --value" 2>/dev/null; }
send_key() { echo "sendkey $1" | socat - UNIX-CONNECT:"$OUT/monitor.sock" >/dev/null; nap "${2:-0.2}"; }
check_lock() { # check_lock <when>
  local sid c state=
  sid=$("${SSH[@]}" "loginctl list-sessions --no-legend | awk '\$4==\"seat0\"{print \$1; exit}'")
  [[ -n "$sid" ]] || fail "$1: no session on seat0 to lock"
  "${SSH[@]}" "loginctl lock-session $sid"
  for _ in $(seq 1 30); do state=$(locked_hint "$sid") || state=; [[ $state == yes ]] && break; nap 1; done
  [[ $state == yes ]] || fail "$1: the session did not lock"
  nap 25
  send_key shift 2
  for c in a l d e r; do send_key $c; done
  nap 1
  [[ "$(locked_hint "$sid")" == yes ]] || fail "$1: the session unlocked before Enter"
  send_key ret
  for _ in $(seq 1 15); do nap 1; state=$(locked_hint "$sid") || state=; [[ $state == no ]] && break; done
  echo "screendump $OUT/lock.png -f png" | socat - UNIX-CONNECT:"$OUT/monitor.sock" >/dev/null 2>&1 || true
  if [[ $state != no ]]; then
    vm_sudo journalctl -b -t kscreenlocker_greet --no-pager -n 30 2>&1 | grep -v Property | sed 's/^/   | /' || true
    fail "$1: the right password and one Enter did not unlock (screenshot lock.png)"
  fi
  log "   $1: the lock screen unlocked with the password and one Enter"
}

# Alt+Print saves the focused window (#1470), pressed on a virtual keyboard: `sendkey` releases both
# keys at once, which the kernel's SysRq handling swallows.
screenshots() { "${SSH[@]}" 'ls ~/Pictures/Screenshots 2>/dev/null | wc -l'; }
check_screenshot_key() { # check_screenshot_key <when>
  local before now=
  before=$(screenshots)
  scp -q "${SSH_OPTS[@]}" -P "$PORT" "$REPO/image/dev/uinput-keys.py" alder@127.0.0.1:/tmp/uinput-keys.py
  "${SSH[@]}" 'export XDG_RUNTIME_DIR=/run/user/$(id -u); systemd-run --user --collect -q -u drill-window gnome-calculator'
  nap 8
  vm_sudo python3 /tmp/uinput-keys.py +alt +print -print -alt
  for _ in $(seq 1 15); do nap 1; now=$(screenshots) || now=; [[ -n $now && $now -gt $before ]] && break; done
  "${SSH[@]}" 'export XDG_RUNTIME_DIR=/run/user/$(id -u); systemctl --user stop drill-window' || true
  [[ -n $now && $now -gt $before ]] || fail "$1: Alt+Print saved no picture of the focused window"
  log "   $1: Alt+Print saved the focused window"
}

# The wallet at sign-in (#1274). pam_kwallet5 makes ~/.local/share/kwalletd in the login manager's
# domain (xdm_t), which may create directories under data_home_t but not under user_home_t, the
# label a home written without the policy's labels gives ~/.local/share. The image's tmpfiles.d
# entry (alder-home-labels.conf) restores the labels at boot. The dev image signs in without a
# password, so the real PAM path is not run. Instead the label is spoiled, systemd-tmpfiles is run
# the way the boot runs it, and a copy of python3 labelled as the login manager's executable (so
# that xdm_t may enter it) makes the directory as the user, in xdm_t, as the PAM module does.
wallet_probe() { # wallet_probe <1 to skip the tmpfiles step>
  local script
  script='d=$(getent passwd alder | cut -d: -f6)/.local/share
mkdir -p $d; rm -rf $d/kwalletd; chcon -t user_home_t $d
if [ "$1" != 1 ]; then systemd-tmpfiles --create --prefix=/var/home; fi
echo label=$(stat -c %C $d | cut -d: -f3)
cp /usr/bin/python3 /var/tmp/xdm-probe; chcon -t xdm_exec_t /var/tmp/xdm-probe
if runcon system_u:system_r:xdm_t:s0 /var/tmp/xdm-probe -c "import os,sys;os.setgid(1000);os.setuid(1000);os.mkdir(sys.argv[1])" $d/kwalletd
then echo mkdir=ok; else echo mkdir=denied; fi
rm -rf $d/kwalletd /var/tmp/xdm-probe'
  "${SSH[@]}" "echo alder | sudo -S -p '' bash -c $(printf %q "$script") probe ${1:-0}" 2>&1
}
wallet_verdict() { # reads wallet_probe's text; prints every problem, fails if there is one
  local t l m bad=0; t=$(cat)
  l=$(sed -n 's/^label=//p' <<<"$t" | head -1); m=$(sed -n 's/^mkdir=//p' <<<"$t" | head -1)
  [[ "$l" == data_home_t ]] || { echo "~/.local/share was not relabelled to data_home_t (got '$l')"; bad=1; }
  [[ "$m" == ok ]] || { echo "the login manager's domain (xdm_t) cannot create ~/.local/share/kwalletd (got '$m')"; bad=1; }
  return $bad
}
check_wallet() { # check_wallet <when>
  local out v skip=0; sabotage bad-home-label && { log "   SABOTAGE bad-home-label: the labels are not restored"; skip=1; }
  out=$(wallet_probe $skip) || true
  if ! v=$(wallet_verdict <<<"$out"); then echo "$out" | sed 's/^/   | /'; fail "$1: the wallet directory: $(paste -sd';' <<<"$v")"; fi
  log "   $1: with the labels spoiled, tmpfiles restores them and xdm_t can create ~/.local/share/kwalletd"
}

# The secret store (#1357), through a real password sign-in. Autologin is switched off, the machine
# is restarted, and the password is typed at the greeter: gnome-keyring, unlocked by the sign-in,
# must own org.freedesktop.secrets and take a secret without a prompt. The machine is restarted at
# once, signed in again, and the secret must still be there.
keyring_probe() { # keyring_probe <store|lookup>
  "${SSH[@]}" 'export XDG_RUNTIME_DIR=/run/user/$(id -u)
    s="org.freedesktop.secrets"
    [ '"$1"' != store ] || printf drill-secret | timeout 20 secret-tool store --label=drill app drill
    echo "owner=$(busctl --user status $s | sed -n "s/^Comm=//p")"
    echo "locked=$(busctl --user get-property $s /org/freedesktop/secrets/collection/login org.freedesktop.Secret.Collection Locked | cut -d" " -f2)"
    echo "secret=$(timeout 20 secret-tool lookup app drill)"' 2>/dev/null
}
keyring_verdict() { # reads keyring_probe's text; prints every problem, fails if there is one
  local t bad=0; t=$(cat)
  grep -qx 'owner=gnome-keyring-d' <<<"$t" || { echo "org.freedesktop.secrets is not gnome-keyring's (got '$(sed -n 's/^owner=//p' <<<"$t")')"; bad=1; }
  grep -qx 'locked=false' <<<"$t" || { echo "the login keyring is not unlocked"; bad=1; }
  grep -qx 'secret=drill-secret' <<<"$t" || { echo "the stored secret did not survive, or could not be stored"; bad=1; }
  return $bad
}
sign_in_after_restart() {
  reboot_vm
  nap 30
  "$VM_DIR/login.sh"
  for _ in $(seq 1 30); do
    nap 5
    [[ "$("${SSH[@]}" 'XDG_RUNTIME_DIR=/run/user/$(id -u) systemctl --user is-active alder-keyring.service' 2>/dev/null)" == active ]] && return 0
  done
  fail "no session after typing the password at the greeter"
}
check_keyring() {
  local out v
  root_sh 'mv /etc/plasmalogin.conf.d/50-alder-dev.conf /var/tmp/autologin.conf'
  sign_in_after_restart
  out=$(keyring_probe store) || true
  v=$(keyring_verdict <<<"$out") || { echo "$out" | sed 's/^/   | /'; fail "after a password sign-in: $(paste -sd';' <<<"$v")"; }
  sabotage lose-secret && { log "   SABOTAGE lose-secret"; "${SSH[@]}" 'rm -f ~/.local/share/keyrings/login.keyring'; }
  sign_in_after_restart
  out=$(keyring_probe lookup) || true
  v=$(keyring_verdict <<<"$out") || { echo "$out" | sed 's/^/   | /'; fail "after a restart and a second sign-in: $(paste -sd';' <<<"$v")"; }
  root_sh 'mv /var/tmp/autologin.conf /etc/plasmalogin.conf.d/50-alder-dev.conf'
  log "   gnome-keyring owns org.freedesktop.secrets, the sign-in password unlocks it, and a secret stored just before a restart is there after it"
}

# The firewall (#1257), with real packets. A network namespace joined to the VM by a veth pair is
# "another computer on the network": it connects to the VM's end while that interface sits in the
# public zone (where every new network lands) and in home, without and with a shared folder. Port
# 8000 is opened by nothing, and the last probe puts the interface in `trusted`, the control that
# shows the listener and the wire work.
firewall_probe() { # firewall_probe <1 to stop firewalld>
  local script
  script='export PATH=/usr/sbin:$PATH
share=/var/lib/samba/usershares
cleanup() { net usershare delete fwprobe >/dev/null 2>&1; kill $web 2>/dev/null; ip netns del fwprobe 2>/dev/null; firewall-cmd -q --zone=public --change-interface=fwprobe0 2>/dev/null; }
trap cleanup EXIT
echo active=$(systemctl is-active firewalld.service)
echo default=$(firewall-cmd --get-default-zone)
echo nic=$(firewall-cmd --get-zone-of-interface=$(ip -4 route show default | cut -d" " -f5 | head -1))
[ "$1" != 1 ] || systemctl stop firewalld.service
ip netns add fwprobe; ip link add fwprobe0 type veth peer name fwprobe1; ip link set fwprobe1 netns fwprobe
ip addr add 10.99.99.1/24 dev fwprobe0; ip link set fwprobe0 up
ip netns exec fwprobe ip addr add 10.99.99.2/24 dev fwprobe1; ip netns exec fwprobe ip link set fwprobe1 up
python3 -m http.server 8000 --bind 10.99.99.1 >/dev/null 2>&1 & web=$!
sleep 2
zone() { firewall-cmd -q --zone=$1 --change-interface=fwprobe0 2>/dev/null; }
try() { ip netns exec fwprobe timeout 3 bash -c "</dev/tcp/10.99.99.1/$1" 2>/dev/null && echo open || echo closed; }
mdns() { firewall-cmd -q --zone=$1 --query-service=mdns && echo open || echo closed; }
smbrule() { firewall-cmd -q --zone=$1 --query-service=samba && echo open || echo closed; }
echo mdns_public=$(mdns public); echo mdns_home=$(mdns home)
zone public; echo public_web=$(try 8000)
mkdir -p /var/tmp/fwshare; chown alder: /var/tmp/fwshare
su alder -c "net usershare add fwprobe /var/tmp/fwshare probe S-1-1-0:R guest_ok=y" || echo share=failed
for _ in $(seq 30); do ss -Htln sport = :445 | grep -q . && break; sleep 1; done
echo listening=$(ss -Htln sport = :445 | grep -q . && echo yes || echo no)
echo shared_rule_public=$(smbrule public)
zone public; echo shared_public_445=$(try 445)
zone home; echo shared_home_445=$(try 445)
net usershare delete fwprobe >/dev/null
for _ in $(seq 30); do ss -Htln sport = :445 | grep -q . || break; sleep 1; done
echo after_rule_home=$(smbrule home)
zone trusted; echo trusted_web=$(try 8000)'
  "${SSH[@]}" "echo alder | sudo -S -p '' bash -c $(printf %q "$script") probe ${1:-0}" 2>&1
}
firewall_verdict() { # reads firewall_probe's text; prints every problem, fails if there is one
  local t bad=0 kv; t=$(cat)
  for kv in active=active default=public nic=public mdns_public=closed mdns_home=open public_web=closed listening=yes \
            shared_rule_public=closed shared_public_445=closed shared_home_445=open after_rule_home=closed trusted_web=open; do
    grep -qx "$kv" <<<"$t" || { echo "expected $kv (got '$(sed -n "s/^${kv%=*}=//p" <<<"$t" | head -1)')"; bad=1; }
  done
  return $bad
}
check_firewall() { # check_firewall <when>
  local out v stop=0; sabotage no-firewall && { log "   SABOTAGE no-firewall: firewalld is stopped"; stop=1; }
  out=$(firewall_probe $stop) || true
  if ! v=$(firewall_verdict <<<"$out"); then echo "$out" | sed 's/^/   | /'; fail "$1: the firewall: $(paste -sd';' <<<"$v")"; fi
  log "   $1: a new network reaches nothing; a shared folder is reachable from a home network only"
}

# The update timer (#1312). The drill's registry is not ghcr.io, so the VM is given the shipped
# signature policy plus one scope: the drill's repository wants a signature by the drill's own key.
root_sh() { "${SSH[@]}" "echo alder | sudo -S -p '' bash -c $(printf %q "$1")"; }
require_signatures() {
  "${SSH[@]}" 'cat >/var/tmp/drill.pub' <"$OUT/drill.pub"
  root_sh 'set -e; mkdir -p /etc/containers/registries.d; cp /var/tmp/drill.pub /etc/containers/drill.pub
    jq ".transports.docker[\"10.0.2.2:5000/alder\"] = [{type:\"sigstoreSigned\", keyPath:\"/etc/containers/drill.pub\", signedIdentity:{type:\"exactRepository\", dockerRepository:\"localhost:5000/alder\"}}]" \
      /usr/share/containers/policy.json >/etc/containers/policy.json
    cp /usr/share/containers/registries.d/*.yaml /etc/containers/registries.d/
    printf "docker:\n  10.0.2.2:5000/alder:\n    use-sigstore-attachments: true\n" >/etc/containers/registries.d/drill.yaml'
}
sign_dev() { # sign what was just pushed as :dev; its digest is in $OUT/b.digest
  COSIGN_PASSWORD= cosign sign --yes --key "$OUT/drill.key" --use-signing-config=false --tlog-upload=false \
    --new-bundle-format=false --allow-insecure-registry "localhost:5000/alder@$(cat "$OUT/b.digest")" >"$OUT/cosign.log" 2>&1 \
    || { cat "$OUT/cosign.log"; fail "cosign could not sign B"; }
}
# Let one of the image's own timers start its service, five seconds from now, and wait for that
# run to end; its journal is left in TIMER_LOG.
# Stops the timer and waits for any already-running invocation of the service to finish first,
# filters strictly to a brand-new InvocationID and post-quiesce timestamp (so a pre-existing run
# after boot or rollback can never be misjudged, #1433), and removes the temporary drill.conf
# drop-in cleanly after the run.
TIMER_LOG=
timer_state() { # timer_state <unit.service>
  root_sh "systemctl is-active $1 2>/dev/null || true"
}
timer_invocation() { # timer_invocation <unit.service>
  root_sh "systemctl show -p InvocationID --value $1 2>/dev/null || true"
}
timer_cleanup() { # timer_cleanup <unit name without suffix>
  root_sh "rm -f /etc/systemd/system/$1.timer.d/drill.conf
    rmdir /etc/systemd/system/$1.timer.d 2>/dev/null || true
    systemctl daemon-reload
    systemctl restart $1.timer 2>/dev/null || true"
}
fire_timer() { # fire_timer <unit name without suffix>
  local u=$1 since prev_inv cur_inv state extra_u="" unit_log settled=0 done=0
  [[ "$u" == alder-update ]] && extra_u="-u alder-updated.service"
  root_sh "systemctl stop $u.timer 2>/dev/null || true
    rm -f /etc/systemd/system/$u.timer.d/drill.conf
    rmdir /etc/systemd/system/$u.timer.d 2>/dev/null || true
    systemctl daemon-reload"
  for _ in $(seq 1 "${TIMER_TRIES:-180}"); do
    state=$(timer_state "$u.service")
    case "$state" in
      active|activating|reloading|deactivating) nap 5 ;;
      *) settled=1; break ;;
    esac
  done
  [[ $settled == 1 ]] || { timer_cleanup "$u"; fail "previous $u.service run did not finish before firing timer (state: ${state:-unknown})"; }
  prev_inv=$(timer_invocation "$u.service")
  since=$(root_sh "mkdir -p /etc/systemd/system/$u.timer.d
    printf '[Timer]\nOnBootSec=\nOnUnitInactiveSec=\nRandomizedDelaySec=0\nAccuracySec=1s\nOnActiveSec=5s\n' >/etc/systemd/system/$u.timer.d/drill.conf
    systemctl daemon-reload; systemctl reset-failed $u.service 2>/dev/null || true
    date +%s; systemctl restart $u.timer")
  TIMER_LOG=
  for _ in $(seq 1 "${TIMER_TRIES:-180}"); do
    nap 5
    cur_inv=$(timer_invocation "$u.service")
    state=$(timer_state "$u.service")
    [[ -n "$cur_inv" && "$cur_inv" != "$prev_inv" ]] || continue
    case "$state" in
      active|activating|reloading|deactivating) continue ;;
    esac
    unit_log=$(root_sh "journalctl -u $u.service --since @$since --no-pager -o cat") || continue
    grep -qE '^(Finished|Failed to start) ' <<<"$unit_log" || continue
    if [[ -n "$extra_u" ]]; then
      TIMER_LOG=$(root_sh "journalctl -u $u.service $extra_u --since @$since --no-pager -o cat") || continue
    else
      TIMER_LOG=$unit_log
    fi
    done=1
    break
  done
  timer_cleanup "$u"
  if [[ $done == 1 ]]; then
    sed 's/^/   | /' <<<"$TIMER_LOG" | tail -12
    return 0
  fi
  fail "the timer did not run $u.service to an end (prev_inv=${prev_inv:-none} cur_inv=${cur_inv:-none} state=${state:-unknown}): $TIMER_LOG"
}
staged_digest() { root_sh 'bootc status --format=json' | jq -r '.status.staged.image.imageDigest // "none"'; }

# The boot menu (#1352): the way back when the newer image's desk never starts and no terminal can
# be reached. The menu is on screen only for its timeout, so the arrow key is tapped through the
# whole restart: the first tap that reaches GRUB stops the countdown, and the menu then waits.
# Entries are newest first, so the previous system is the second line.
key() { echo "sendkey $1" | socat - UNIX-CONNECT:"$OUT/monitor.sock" >/dev/null; }
boot_previous() { # restart and choose the previous system in the boot menu
  local before; before=$(boot_id) || before=
  vm_sudo systemctl reboot || true
  if sabotage no-menu-pick; then log "   SABOTAGE no-menu-pick: the menu is left alone"
  else
    for _ in $(seq 1 "${MENU_TAPS:-150}"); do key down; nap 0.4; done
    [[ -z "$(boot_id)" ]] || fail "a system started although the arrow key was tapped all through the restart"
    echo "screendump $OUT/boot-menu.png -f png" | socat - UNIX-CONNECT:"$OUT/monitor.sock" >/dev/null
    for _ in 1 2 3 4 5; do key up; nap 0.3; done
    key down; nap 1
    echo "screendump $OUT/boot-menu-previous.png -f png" | socat - UNIX-CONNECT:"$OUT/monitor.sock" >/dev/null
    key ret
  fi
  await_new_boot "$before" || exit 1
}
# What the menu lists, one line per deployment: each must carry the name of the system it starts.
# ostree leaves the lines alone unless the kernel or its arguments change, so they can name images
# that are long gone, or be two identical lines.
titles_verdict() { # titles_verdict <name of the default> <name of the previous>; reads the titles
  local t; t=$(cat)
  [[ "$1" != "$2" ]] && grep -qxF "$1 (ostree:0)" <<<"$t" && grep -qxF "$2 (ostree:1)" <<<"$t"
}
system_name() { "${SSH[@]}" 'sed -n "s/^PRETTY_NAME=\"\(.*\)\"/\1/p" /usr/lib/os-release'; }
menu_titles() { root_sh 'sed -n "s/^title //p" /boot/loader/entries/*.conf'; }
# The newer image is up and has no desk. `systemctl is-active` is asked for a while, so a slow
# start is not taken for a broken one.
expect_no_session() {
  local out
  for _ in $(seq 1 12); do
    out=$(session_probe) || out=
    session_verdict <<<"$out" >/dev/null && fail "$1: the session came up on the broken image"
    nap 5
  done
  log "   $1: no session ($(session_verdict <<<"$out" | head -3 | paste -sd';'))"
}

start_vm() {
  claim_slot || return 1
  # A fresh WSL session picks up the kvm group; WSL interop is occasionally flaky, so retry.
  for attempt in 1 2 3 4 5; do
    if command -v wsl.exe >/dev/null && [ -n "${WSL_DISTRO_NAME:-}" ]; then
      wsl.exe -d "$WSL_DISTRO_NAME" -u "$USER" -- bash -lc "ALDER_OUT='$OUT' ALDER_DISPLAY='${ALDER_DISPLAY:-}' ALDER_XRES='${ALDER_XRES:-}' ALDER_YRES='${ALDER_YRES:-}' '$VM_DIR/run-vm.sh'" >"$OUT/qemu.log" 2>&1 &
    else
      "$VM_DIR/run-vm.sh" >"$OUT/qemu.log" 2>&1 &
    fi
    nap 15
    if [ -n "$(vm_pid)" ]; then return 0; fi
    log "   QEMU did not start (attempt $attempt): $(tail -1 "$OUT/qemu.log")"
  done
  return 1
}

if [[ "${DRILL_SELFTEST:-0}" == 1 ]]; then
  ok='ostree-finalize-staged.service: Deactivated successfully.'
  finalize_verdict <<<"$ok" || fail "selftest: a good journal was rejected"
  ! finalize_verdict <<<"" >/dev/null || fail "selftest: an empty journal passed"
  ! finalize_verdict <<<'ostree-finalize-staged[1]: Remounting /boot read-write: Invalid argument
ostree-finalize-staged.service: Failed with result exit-code' >/dev/null || fail "selftest: the /boot fault passed"
  ! finalize_verdict <<<"$ok
Remounting /boot read-write: Invalid argument" >/dev/null || fail "selftest: Remounting /boot after success passed"
  echo 'btrfs /dev/vda3[/ostree/deploy]' | boot_verdict || fail "selftest: a btrfs /boot was rejected"
  ! echo 'vfat /dev/vda2' | boot_verdict >/dev/null || fail "selftest: a vfat /boot passed"
  # The wallet verdict: labels restored and the directory made passes; each fault fails it.
  wallet_verdict <<<$'label=data_home_t\nmkdir=ok' >/dev/null || fail "selftest: a good wallet probe was rejected"
  ! wallet_verdict <<<$'label=user_home_t\nmkdir=denied' >/dev/null || fail "selftest: unrestored labels passed"
  ! wallet_verdict <<<$'label=data_home_t\nmkdir=denied' >/dev/null || fail "selftest: a denied mkdir passed"
  ! wallet_verdict <<<"" >/dev/null || fail "selftest: an empty wallet probe passed"
  kr=$'owner=gnome-keyring-d\nlocked=false\nsecret=drill-secret'
  keyring_verdict <<<"$kr" >/dev/null || fail "selftest: a good keyring probe was rejected"
  ! keyring_verdict <<<"" >/dev/null || fail "selftest: an empty keyring probe passed"
  ! keyring_verdict <<<"${kr/gnome-keyring-d/ksecretd}" >/dev/null || fail "selftest: another provider passed"
  ! keyring_verdict <<<"${kr/locked=false/locked=true}" >/dev/null || fail "selftest: a locked keyring passed"
  ! keyring_verdict <<<"${kr/secret=drill-secret/secret=}" >/dev/null || fail "selftest: a lost secret passed"
  fw=$'active=active\ndefault=public\nnic=public\nmdns_public=closed\nmdns_home=open\npublic_web=closed\nlistening=yes\nshared_rule_public=closed\nshared_public_445=closed\nshared_home_445=open\nafter_rule_home=closed\ntrusted_web=open'
  firewall_verdict <<<"$fw" >/dev/null || fail "selftest: a good firewall probe was rejected"
  ! firewall_verdict <<<"" >/dev/null || fail "selftest: an empty firewall probe passed"
  ! firewall_verdict <<<"${fw/shared_public_445=closed/shared_public_445=open}" >/dev/null || fail "selftest: a share open to a public network passed"
  ! firewall_verdict <<<"${fw/shared_home_445=open/shared_home_445=closed}" >/dev/null || fail "selftest: a share closed on a home network passed"
  ! firewall_verdict <<<"${fw/trusted_web=open/trusted_web=closed}" >/dev/null || fail "selftest: a probe whose control does not connect passed"
  # The session verdict: the good probe passes, and each fault the check exists for fails it.
  good='kwin=active
workspace=active
taskbar=active
taskbar_restarts=0
taskbar_process=1
kwin_process=1
plasmashell_process=0
unit_alder-launcher=active
unit_alder-notifyd=active
unit_alder-quick-settings=active
unit_alder-lockd=active
unit_alder-screenshot=active
unit_alder-appearance=active
unit_alder-wallpaper=active
unit_alder-terminal=active
f12_registered=1
screenshot_keys=1
terminal_pss_kb=15600
failed='
  session_verdict <<<"$good" >/dev/null || fail "selftest: a good session was rejected"
  ! session_verdict <<<"" >/dev/null || fail "selftest: an empty probe (no user manager) passed"
  ! session_verdict <<<"${good/taskbar=active/taskbar=failed}" >/dev/null || fail "selftest: a failed taskbar passed"
  ! session_verdict <<<"${good/taskbar_process=1/taskbar_process=0}" >/dev/null || fail "selftest: no taskbar process passed"
  ! session_verdict <<<"${good/kwin=active/kwin=inactive}" >/dev/null || fail "selftest: no KWin passed"
  ! session_verdict <<<"${good/plasmashell_process=0/plasmashell_process=1}" >/dev/null || fail "selftest: plasmashell running passed"
  ! session_verdict <<<"${good/unit_alder-notifyd=active/unit_alder-notifyd=inactive}" >/dev/null || fail "selftest: a dead shell unit passed"
  ! session_verdict <<<"${good/f12_registered=1/f12_registered=0}" >/dev/null || fail "selftest: an unregistered F12 passed"
  ! session_verdict <<<"${good/screenshot_keys=1/screenshot_keys=0}" >/dev/null || fail "selftest: unregistered screenshot keys passed"
  ! session_verdict <<<"${good/terminal_pss_kb=15600/terminal_pss_kb=126695}" >/dev/null || fail "selftest: an idle Terminal over budget passed"
  ! session_verdict <<<"${good/terminal_pss_kb=15600/terminal_pss_kb=}" >/dev/null || fail "selftest: an unmeasured Terminal passed"
  ! session_verdict <<<"${good/failed=/failed=alder-launcher.service}" >/dev/null || fail "selftest: a failed user unit passed"
  # The wait for a reboot: the same boot (still shutting down, or down) is not enough, a new one is.
  st=$(mktemp); nap() { :; }
  boot_id() { local n; n=$(cat "$st"); echo $((n + 1)) > "$st"; case $n in [0-2]) echo old ;; [3-4]) return 1 ;; *) echo new ;; esac; }
  echo 0 > "$st"; await_new_boot old || fail "selftest: a machine that came back new was not recognised"
  [[ $(cat "$st") == 6 ]] || fail "selftest: the old boot answering was taken for the new one"
  boot_id() { echo old; }; BOOT_TRIES=3
  ! await_new_boot old >/dev/null 2>&1 || fail "selftest: the same boot passed as rebooted"
  ! await_new_boot "" >/dev/null 2>&1 || fail "selftest: no boot id passed"
  rm -f "$st"
  titles_verdict 'New' 'Old' <<<$'Old (ostree:1)\nNew (ostree:0)' || fail "selftest: a good menu was rejected"
  ! titles_verdict 'New' 'Old' <<<$'Older (ostree:1)\nNew (ostree:0)' || fail "selftest: a stale menu passed"
  ! titles_verdict 'Same' 'Same' <<<$'Same (ostree:1)\nSame (ostree:0)' || fail "selftest: two identical entries passed"
  ! titles_verdict 'New' 'Old' <<<'New (ostree:0)' || fail "selftest: a menu with one entry passed"
  # WSL display forwarding (#1462): ALDER_DISPLAY=none and resolution reach run-vm.sh via wsl.exe.
  wsl_dir=$(mktemp -d)
  (
    OUT=$wsl_dir
    claim_slot() { return 0; }
    vm_pid() { echo 12345; }
    wsl.exe() { printf '%s\n' "$*" >"$wsl_dir/wsl.args"; }
    WSL_DISTRO_NAME=TestDistro ALDER_DISPLAY=none ALDER_XRES=2560 ALDER_YRES=1600 start_vm
    wait
  ) || fail "selftest: start_vm failed under stubbed wsl.exe"
  grep -q "ALDER_DISPLAY='none'" "$wsl_dir/wsl.args" || fail "selftest: start_vm dropped ALDER_DISPLAY=none on WSL"
  grep -q "ALDER_XRES='2560'" "$wsl_dir/wsl.args" || fail "selftest: start_vm dropped ALDER_XRES on WSL"
  grep -q "ALDER_YRES='1600'" "$wsl_dir/wsl.args" || fail "selftest: start_vm dropped ALDER_YRES on WSL"
  rm -rf "$wsl_dir"
  # fire_timer quiescing, InvocationID filtering, and drill.conf cleanup (#1433).
  ft_dir=$(mktemp -d)
  (
    nap() { :; }
    echo 0 >"$ft_dir/poll"
    echo 0 >"$ft_dir/armed"
    : >"$ft_dir/ops"
    root_sh() {
      local cmd=$1 n armed
      printf '%s\n' "$cmd" >>"$ft_dir/ops"
      case "$cmd" in
        *"systemctl is-active "*)
          n=$(cat "$ft_dir/poll"); n=$((n + 1)); echo "$n" >"$ft_dir/poll"
          armed=$(cat "$ft_dir/armed")
          if [[ "$armed" == 0 ]]; then
            # Pre-existing run is still activating on polls 1-2, finishes on poll 3.
            if [[ $n -le 2 ]]; then echo activating; else echo inactive; fi
          else
            # Poll 4: timer not fired yet (still old inv, inactive).
            # Poll 5: new run activating. Poll 6+: new run finished.
            if [[ $n -eq 5 ]]; then echo activating; else echo inactive; fi
          fi ;;
        *"InvocationID"*)
          n=$(cat "$ft_dir/poll"); armed=$(cat "$ft_dir/armed")
          if [[ "$armed" == 0 || $n -le 4 ]]; then echo old-inv-111; else echo new-inv-222; fi ;;
        *"OnActiveSec=5s"*)
          echo 1 >"$ft_dir/armed"
          echo 1700000100 ;;
        *"journalctl -u alder-update.service -u alder-updated.service --since @1700000100"*)
          printf 'system update check finished state=idle\nFinished alder-update.service.\n' ;;
        *"journalctl -u alder-update.service --since @1700000100"*)
          printf 'Finished alder-update.service.\n' ;;
        *"journalctl"*)
          printf 'STALE-PREEXISTING-RUN\nFinished alder-update.service.\n' ;;
      esac
    }
    TIMER_TRIES=10 fire_timer alder-update >/dev/null
    printf '%s\n' "$TIMER_LOG" >"$ft_dir/log"
  ) || fail "selftest: fire_timer failed when waiting out a pre-existing run"
  grep -q 'systemctl stop alder-update.timer' "$ft_dir/ops" || fail "selftest: fire_timer did not stop the timer first"
  grep -q 'system update check finished state=idle' "$ft_dir/log" || fail "selftest: fire_timer did not capture the new run's journal"
  ! grep -q 'STALE-PREEXISTING-RUN' "$ft_dir/log" || fail "selftest: fire_timer captured a pre-existing run"
  [[ "$(grep -c 'rm -f /etc/systemd/system/alder-update.timer.d/drill.conf' "$ft_dir/ops")" -ge 2 ]] \
    || fail "selftest: fire_timer did not clean up drill.conf after the run"
  # If no new InvocationID ever arrives, fire_timer must fail (never judge the old run) and clean up.
  : >"$ft_dir/ops2"
  if (
    nap() { :; }
    root_sh() {
      printf '%s\n' "$1" >>"$ft_dir/ops2"
      case "$1" in
        *"systemctl is-active "*) echo inactive ;;
        *"InvocationID"*) echo stuck-old-inv ;;
        *"OnActiveSec=5s"*) echo 1700000200 ;;
        *"journalctl"*) printf 'Finished stale run.\n' ;;
      esac
    }
    TIMER_TRIES=3 fire_timer alder-update >/dev/null 2>&1
  ); then
    fail "selftest: fire_timer judged a pre-existing InvocationID when no new run started"
  fi
  [[ "$(grep -c 'rm -f /etc/systemd/system/alder-update.timer.d/drill.conf' "$ft_dir/ops2")" -ge 2 ]] \
    || fail "selftest: fire_timer did not clean up drill.conf on timeout"
  rm -rf "$ft_dir"
  log "selftest: the journal and /boot verdicts accept good input and reject the fault, and a reboot is a new boot id, and the session verdict rejects each broken session, and fire_timer waits out pre-existing runs and cleans up drill.conf, and WSL forwards ALDER_DISPLAY=none"; exit 0
fi
# The default apps (issues 138, 144): the three Flatpaks arrive by
# themselves after first boot (alder-flatpak-preinstall.service, from Flathub, over the VM's NAT).
apps_present() { # apps_present <what>
  # What the image lists (Bazaar, Chrome, VS Code and GNOME's everyday apps, #281), read from the VM
  # itself, so the list lives in one place. The count guards against an empty list passing.
  local want have app
  want=$("${SSH[@]}" "sed -n 's/^\[Flatpak Preinstall \(.*\)\]\$/\1/p' /usr/share/flatpak/preinstall.d/*.preinstall" | tr '\n' ' ')
  [[ $(wc -w <<<"$want") -ge 18 ]] || fail "$1: the image lists too few preinstalled apps: $want"
  ! grep -qE "MissionCenter|Nautilus|TextEditor" <<<"$want" || fail "$1: the image lists an app that Alder replaces with its own"
  for _ in $(seq 1 180); do   # up to 30 minutes: Chrome and VS Code are a few hundred MB each, GNOME's runtime about a gigabyte
    have=$("${SSH[@]}" "flatpak list --system --columns=application" 2>/dev/null || true)
    missing=; for app in $want; do grep -qx "$app" <<<"$have" || missing="$missing $app"; done
    [[ -z "$missing" ]] && break
    # A unit that has restarted five times is not waiting for a download: stop with its first lines.
    n=$("${SSH[@]}" "systemctl show -p NRestarts --value alder-flatpak-preinstall" 2>/dev/null || echo 0)
    [[ "${n:-0}" -ge 5 ]] && { vm_sudo journalctl -u alder-flatpak-preinstall --no-pager | head -40
      fail "$1: alder-flatpak-preinstall keeps failing (restarted $n times)"; }
    sleep 10
  done
  [[ -z "$missing" ]] || { vm_sudo journalctl -u alder-flatpak-preinstall --no-pager | tail -20; fail "$1: Flatpaks missing:$missing"; }
  for app in $want; do
    [[ $app == org.freedesktop.Platform.* ]] && continue   # runtimes (the codecs extension) export no launcher
    "${SSH[@]}" "test -f /var/lib/flatpak/exports/share/applications/$app.desktop" || fail "$1: $app exports no desktop file"
  done
  # Alder's theme draws the everyday apps by icon name (#1374), so each tile needs a launcher that asks for it.
  "${SSH[@]}" 'for f in /usr/share/icons/Alder/scalable/apps/org.*.svg; do n=$(basename "$f" .svg)
      grep -qsx "Icon=$n" /usr/share/applications/$n.desktop /var/lib/flatpak/exports/share/applications/$n.desktop \
        || { echo "no launcher asks for $n" >&2; exit 1; }
    done' || fail "$1: an app's icon name is not the one Alder's theme draws"
  log "   $want are installed"
}

# The default apps keep coming until they are there, and only then (#1432): an app the user removed
# stays removed, and one that could not be fetched arrives by itself once Flathub answers again.
check_default_apps_retry() { # check_default_apps_retry <what>
  local app=org.gnome.Characters ref
  ref=$("${SSH[@]}" "flatpak info --system --show-ref $app") || fail "$1: $app is not installed"
  vm_sudo flatpak uninstall --system --noninteractive $app >/dev/null || fail "$1: could not remove $app"
  vm_sudo rm /var/lib/alder/flatpak-preinstalled || fail "$1: a finished first install left no stamp"
  vm_sudo systemctl restart alder-flatpak-preinstall
  preinstall_done "$1: with $app removed by the user"
  ! "${SSH[@]}" "flatpak info --system $app" >/dev/null 2>&1 || fail "$1: the removed $app was installed again"
  # Now make it an app that never arrived, with Flathub out of reach.
  vm_sudo "bash -c 'v=\$(ostree config --repo=/var/lib/flatpak/repo get core.xa.preinstalled); v=\$(echo \"\$v\" | sed \"s|$ref;||\"); ostree config --repo=/var/lib/flatpak/repo set core.xa.preinstalled \"\$v\"; rm /var/lib/alder/flatpak-preinstalled; cp /etc/hosts /root/hosts.drill; echo 127.0.0.1 dl.flathub.org flathub.org >> /etc/hosts; systemctl restart alder-flatpak-preinstall'" \
    || fail "$1: could not take Flathub away"
  sleep 30
  vm_sudo journalctl -u alder-flatpak-preinstall -b --no-pager | grep -q "still missing.*$app" \
    || { vm_sudo journalctl -u alder-flatpak-preinstall -b --no-pager | tail -20; fail "$1: without Flathub the unit did not say that $app is missing"; }
  vm_sudo cp /root/hosts.drill /etc/hosts
  preinstall_done "$1: with Flathub back"
  "${SSH[@]}" "flatpak info --system $app" >/dev/null 2>&1 || fail "$1: $app did not arrive once Flathub was back"
  log "   $1: a removed default app stays removed; one that could not be fetched arrives by itself"
}
preinstall_done() { # preinstall_done <what>: the unit ran to success and stopped
  for _ in $(seq 1 90); do   # up to 15 minutes: the unit waits at most five between tries
    [[ "$("${SSH[@]}" 'systemctl show -p SubState -p Result --value alder-flatpak-preinstall' | tr '\n' ' ')" == *success*dead* ]] \
      || [[ "$("${SSH[@]}" 'systemctl show -p SubState -p Result --value alder-flatpak-preinstall' | tr '\n' ' ')" == *dead*success* ]] && return 0
    sleep 10
  done
  vm_sudo journalctl -u alder-flatpak-preinstall -b --no-pager | tail -20
  fail "$1: alder-flatpak-preinstall did not finish"
}
# Apps update themselves (#1361). One preinstalled app is put back one commit and left running; the
# image's timer must bring it to Flathub's newest without ending it, and its next start runs that.
# It stays running, so it must be one that asks no portal for permission: Clocks asks for the location,
# and while that question is open xdg-desktop-portal 1.22 can hang (#1421).
APP_TO_UPDATE=org.gnome.font-viewer
app_running_commit() { # the commit of the running instance, empty when it does not run
  "${SSH[@]}" "XDG_RUNTIME_DIR=/run/user/\$(id -u) flatpak ps --columns=application,commit" 2>/dev/null \
    | awk -v a="$APP_TO_UPDATE" '$1 == a { print $2; exit }'
}
start_app() {
  "${SSH[@]}" "XDG_RUNTIME_DIR=/run/user/\$(id -u) systemd-run --user --collect --unit=drill-app flatpak run $APP_TO_UPDATE" >/dev/null 2>&1
  for _ in $(seq 1 30); do nap 2; [[ -z "$(app_running_commit)" ]] || return 0; done
  fail "$APP_TO_UPDATE did not start"
}
stop_app() {
  "${SSH[@]}" "XDG_RUNTIME_DIR=/run/user/\$(id -u) systemctl --user stop drill-app.service; XDG_RUNTIME_DIR=/run/user/\$(id -u) flatpak kill $APP_TO_UPDATE" >/dev/null 2>&1 || true
  for _ in $(seq 1 30); do [[ -n "$(app_running_commit)" ]] || return 0; nap 2; done
  fail "$APP_TO_UPDATE did not stop"
}
installed_commit() { "${SSH[@]}" "flatpak info --system --show-commit $APP_TO_UPDATE"; }
check_app_updates() { # check_app_updates <when>
  local newest old running
  [[ "$("${SSH[@]}" 'systemctl is-enabled alder-flatpak-update.timer; systemctl is-active alder-flatpak-update.timer' | paste -sd' ')" == "enabled active" ]] \
    || fail "$1: the app update timer is not enabled and running"
  newest=$("${SSH[@]}" "flatpak remote-info --system --show-commit flathub $APP_TO_UPDATE")
  old=$("${SSH[@]}" "flatpak remote-info --system --log flathub $APP_TO_UPDATE" | sed -n 's/^ *Commit: *//p' | grep -v "^$newest$" | head -1)
  [[ -n "$newest" && -n "$old" ]] || fail "$1: Flathub gave no older commit of $APP_TO_UPDATE (newest '$newest')"
  vm_sudo "flatpak update --system --noninteractive --commit=$old $APP_TO_UPDATE" >/dev/null
  [[ "$(installed_commit)" == "$old" ]] || fail "$1: $APP_TO_UPDATE could not be put back to an older commit"
  start_app
  running=$(app_running_commit)
  [[ "$old" == "$running"* ]] || fail "$1: the running $APP_TO_UPDATE is not the old one (runs '$running', installed $old)"
  fire_timer alder-flatpak-update
  [[ "$(installed_commit)" == "$newest" ]] || fail "$1: the timer did not update $APP_TO_UPDATE"
  [[ "$(app_running_commit)" == "$running" ]] || fail "$1: the update ended or replaced the running $APP_TO_UPDATE"
  stop_app; start_app
  running=$(app_running_commit)
  [[ "$newest" == "$running"* ]] || fail "$1: the next start of $APP_TO_UPDATE does not run the update (runs '$running')"
  stop_app
  log "   $1: the timer updated $APP_TO_UPDATE under a running instance; its next start runs the new commit"
}

if [[ "${SKIP_INSTALL:-0}" != 1 ]]; then
log "1. install image A onto a fresh disk (tracking 10.0.2.2:5000/alder:dev)"
podman tag localhost:5000/alder:$A localhost:5000/alder:dev
podman push -q --tls-verify=false localhost:5000/alder:dev
rm -rf "$OUT/alder-oci" "$OUT/alder-dev.raw"
podman save -q --format oci-dir -o "$OUT/alder-oci" localhost:5000/alder:$A
podman save -q --format docker-archive localhost:5000/alder:$A | docker load -q
truncate -s 30G "$OUT/alder-dev.raw"
cp /usr/share/OVMF/OVMF_VARS_4M.fd "$OUT/vars.fd"
docker run --rm --privileged --pid=host --security-opt label=disable \
  -v /dev:/dev -v /var/lib/containers:/var/lib/containers -v "$OUT":/output \
  localhost:5000/alder:$A bootc install to-disk --via-loopback --generic-image --filesystem "$FILESYSTEM" ${KARGS} \
  --source-imgref oci:/output/alder-oci --target-imgref 10.0.2.2:5000/alder:dev \
  --enforce-container-sigpolicy \
  --skip-fetch-check /output/alder-dev.raw >"$OUT/install.log" 2>&1
if [[ "$FILESYSTEM" == btrfs ]]; then
  # bootc makes one plain btrfs filesystem. The layout the installer must produce has /var/home
  # in its own subvolume (#253), so the drill makes it here and checks it survives A -> B -> A.
  log "   giving /var/home its own btrfs subvolume"
  docker run --rm --privileged --pid=host --security-opt label=disable -v /dev:/dev -v "$OUT":/output     localhost:5000/alder:$A bash -euc '
      dev=$(losetup -fP --show /output/alder-dev.raw); trap "umount /run/mp 2>/dev/null; losetup -d $dev" EXIT
      part=; for _ in $(seq 1 30); do part=$(blkid -o device -t TYPE=btrfs ${dev}p* 2>/dev/null | head -1); [ -n "$part" ] && break; partprobe $dev 2>/dev/null; sleep 1; done; [ -n "$part" ] || { echo "no btrfs partition on $dev"; exit 1; }; mkdir -p /run/mp; mount -o compress=zstd:1 "$part" /run/mp
      var=$(echo /run/mp/ostree/deploy/*/var)
      mv "$var/home" "$var/home.old"; btrfs subvolume create "$var/home"
      cp -a --reflink=auto "$var/home.old/." "$var/home/"; rm -rf "$var/home.old"
      btrfs subvolume list /run/mp' | sed 's/^/   /'
fi
fi

log "2. boot A"
start_vm
wait_ssh
log "   running: $(build_marker)"
vm_sudo bootc status --format=humanreadable | sed 's/^/   /'
log "   layout:"
"${SSH[@]}" 'lsblk -f -o NAME,FSTYPE,MOUNTPOINTS' | sed 's/^/   /'
[[ "$FILESYSTEM" != btrfs ]] || vm_sudo btrfs subvolume list /sysroot | sed 's/^/   /'
"${SSH[@]}" 'findmnt -n -o TARGET,SOURCE,OPTIONS /sysroot /var /boot; cat /proc/cmdline' | sed 's/^/   /'
gpt_auto_evidence
check_boot "image A"
# The boot menu stays long enough to press a key (#1352; bootc's own grub.cfg allows one second).
root_sh 'grep -x "set timeout=[0-9]*" /boot/grub2/grub.cfg | tail -1 | grep -qx "set timeout=5"' \
  || fail "the installed boot menu does not wait five seconds"
if sabotage break-session; then
  log "   SABOTAGE break-session: the taskbar unit cannot start"
  "${SSH[@]}" 'export XDG_RUNTIME_DIR=/run/user/$(id -u); d=$HOME/.config/systemd/user/alder-taskbar.service.d; mkdir -p $d
    printf "[Service]\nExecStart=\nExecStart=/bin/false\n" >$d/90-break.conf; systemctl --user daemon-reload; systemctl --user restart alder-taskbar.service' || true
fi
check_session "image A" a
check_f12 "image A"
check_lock "image A"
check_screenshot_key "image A"
check_wallet "image A"
check_firewall "image A"
log "   a toast taken away under the pointer leaves the notification service running (#1452)"
"$VM_DIR/check-toasts.sh" | sed 's/^/   /' || fail "image A: a toast taken away under the pointer (see check-toasts above)"
"${SSH[@]}" 'echo drill-home-survives > /var/home/alder/drill-marker; sync'
expect_build "$A" "image A"
name_a=$(system_name)
apps_present "image A"
check_app_updates "image A"
log "   alder-log reaches the journal (#605)"
"$VM_DIR/check-journal.sh" | sed 's/^/   /' || fail "alder-log: the journal path does not work"
check_default_apps_retry "image A"

log "3. publish B as :dev; the update timer refuses it unsigned and stages it signed"
command -v cosign >/dev/null || fail "cosign is needed to sign image B"
[[ "$("${SSH[@]}" 'systemctl is-enabled alder-update.timer; systemctl is-active alder-update.timer' | paste -sd' ')" == "enabled active" ]] \
  || fail "the image's update timer is not enabled and running"
rm -f "$OUT/drill.key" "$OUT/drill.pub"
(cd "$OUT" && COSIGN_PASSWORD= cosign generate-key-pair --output-key-prefix drill >/dev/null 2>&1) || fail "cosign could not make a key"
if sabotage no-sig-policy; then log "   SABOTAGE no-sig-policy"; else require_signatures; fi
if sabotage no-upgrade; then
  log "   SABOTAGE no-upgrade: B is not published"
  fire_timer alder-update
else
  podman tag localhost:5000/alder:$B localhost:5000/alder:dev
  podman push -q --tls-verify=false --digestfile "$OUT/b.digest" localhost:5000/alder:dev
  fire_timer alder-update
  grep -q 'A signature was required, but no signature exists' <<<"$TIMER_LOG" \
    || fail "the unsigned image was not refused"
  [[ "$(staged_digest)" == none ]] || fail "an unsigned image was staged"
  [[ "$("${SSH[@]}" 'systemctl show -p NRestarts --value alder-update.service')" == 0 ]] \
    || fail "the refused run was restarted"
  log "   the unsigned B is refused and nothing is staged"
  sign_dev
  nic=$("${SSH[@]}" "ip -4 route show default | cut -d' ' -f5 | head -1")
  root_sh "nmcli device modify $nic connection.metered yes" >/dev/null
  fire_timer alder-update
  grep -q 'the connection is metered' <<<"$TIMER_LOG" || fail "a metered connection was not skipped"
  [[ "$(staged_digest)" == none ]] || fail "an image was staged over a metered connection"
  root_sh "nmcli device modify $nic connection.metered unknown" >/dev/null
  before_stage=$(boot_id)
  fire_timer alder-update
  [[ "$(staged_digest)" == "$(cat "$OUT/b.digest")" ]] || fail "the timer did not stage the signed B"
  nap 30
  [[ "$(boot_id)" == "$before_stage" ]] || fail "the machine restarted by itself after staging"
  [[ "$(build_marker | head -1)" == "ALDER_BUILD=$A" ]] || fail "B runs before any restart"
  for _ in $(seq 1 12); do
    said=$("${SSH[@]}" 'XDG_RUNTIME_DIR=/run/user/$(id -u) systemctl --user is-active alder-update-notify.service' || true)
    noticed=$("${SSH[@]}" 'XDG_RUNTIME_DIR=/run/user/$(id -u) journalctl --user -b -u alder-update-notify.service --no-pager -o cat' 2>/dev/null || true)
    [[ "$said" == active ]] && grep -q 'raised update-ready notification' <<<"$noticed" && break; nap 5
  done
  [[ "$said" == active ]] && grep -q 'raised update-ready notification' <<<"$noticed" \
    || fail "the session did not say that an update is ready (alder-update-notify.service is $said)"
  log "   the signed B is staged by the timer, the machine did not restart, and the session was told"
fi
# The staged deployment is only applied at shutdown by this unit, which libostree starts when it
# stages: if it is not active now, the reboot would drop the update (#502).
staged=$("${SSH[@]}" 'systemctl is-active ostree-finalize-staged.service; ls /run/ostree 2>&1' | paste -sd' ')
log "   before the reboot: finalize unit, /run/ostree: $staged"
sabotage no-upgrade || [[ "$staged" == active\ * ]] || { boot_evidence; fail "the update is staged but ostree-finalize-staged is not active: the reboot would drop it ($staged)"; }
if sabotage lose-home; then log "   SABOTAGE lose-home"; "${SSH[@]}" 'rm -f /var/home/alder/drill-marker'; fi
if sabotage lose-apps; then log "   SABOTAGE lose-apps"; vm_sudo rm -f /var/lib/flatpak/exports/share/applications/com.google.Chrome.desktop; fi
if sabotage esp-over-boot; then
  log "   SABOTAGE esp-over-boot"; vm_sudo 'mount /dev/vda2 /boot'
  check_boot "before the restart"
fi
reboot_vm
log "   running: $(build_marker | head -1)"
check_boot "image B"
expect_build "$B" "after the upgrade"
name_b=$(system_name)
check_session "image B" b
apps_present "after the upgrade"   # still there: /var survives, and nothing re-installs
# The check that would have caught the /boot fault: the previous boot finalised the staged
# deployment (and it did not fail while remounting /boot).
fin=$(vm_sudo journalctl -b -1 -u ostree-finalize-staged --no-pager)
echo "$fin" | tail -3 | sed 's/^/   /'
msg=$(finalize_verdict <<<"$fin") || fail "$msg"

log "4. roll back to A"
if sabotage no-rollback; then log "   SABOTAGE no-rollback"; else
vm_sudo bootc rollback | tail -2 | sed 's/^/   /'
fi
reboot_vm
log "   running: $(build_marker | head -1)"
check_boot "image A again"
expect_build "$A" "after the rollback"
if ! sabotage no-rollback && ! sabotage no-upgrade; then
  log "   the update timer does not bring back the image that was rolled back from"
  fire_timer alder-update
  grep -qE 'kept as the previous system|system update check finished.*state="?idle"?' <<<"$TIMER_LOG" \
    || fail "after the rollback the timer did not skip the image left behind"
  [[ "$(staged_digest)" == none ]] || fail "after the rollback the timer staged the image left behind"
fi
vm_sudo bootc status --format=humanreadable | sed 's/^/   /'

log "5. the secret store through a password sign-in"
check_keyring

# 6. The same way back without a working desk or a terminal (#1352). C is B with KWin replaced by
# `false`: it boots, and neither the login screen nor the session ever starts.
log "6. a newer image whose desk never starts: the previous system, chosen in the boot menu"
printf 'FROM localhost:5000/alder:%s\nRUN ln -sf /usr/bin/false /usr/bin/kwin_wayland && echo ALDER_BUILD=broken >/usr/lib/alder-build\n' "$B" \
  | podman build -q -t localhost:5000/alder:broken -f - "$OUT" >/dev/null
podman tag localhost:5000/alder:broken localhost:5000/alder:dev
podman push -q --tls-verify=false --digestfile "$OUT/b.digest" localhost:5000/alder:dev
sign_dev
fire_timer alder-update
[[ "$(staged_digest)" == "$(cat "$OUT/b.digest")" ]] || fail "the timer did not stage the broken image"
reboot_vm
expect_build broken "after the broken update"
expect_no_session "the broken image"
titles=$(menu_titles); sed 's/^/   menu entry: /' <<<"$titles"
# C is B with one thing broken, so it carries B's name.
titles_verdict "$name_b" "$name_a" <<<"$titles" \
  || fail "the boot menu does not name the systems it starts ('$name_b', then '$name_a'): $(paste -sd';' <<<"$titles")"

boot_previous
expect_build "$A" "the previous entry from the menu"
check_session "the previous entry from the menu" previous
log "   choosing in the menu lasts for one start: a plain restart is back on the newer image"
reboot_vm
expect_build broken "a plain restart after choosing in the menu"

log "   the previous entry again, then bootc rollback to stay on it"
boot_previous
expect_build "$A" "the previous entry from the menu, the second time"
vm_sudo bootc rollback | tail -2 | sed 's/^/   /'
reboot_vm
expect_build "$A" "a plain restart after bootc rollback"
check_session "stayed on the previous system" stayed
fire_timer alder-update
grep -qE 'kept as the previous system|system update check finished.*state="?idle"?' <<<"$TIMER_LOG" \
  || fail "the timer did not skip the broken image"
[[ "$(staged_digest)" == none ]] || fail "the timer staged the broken image again"
vm_sudo bootc status --format=humanreadable | sed 's/^/   /'
log "done; the VM is left running"
