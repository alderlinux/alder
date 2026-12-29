#!/usr/bin/env bash
# Helpers for the dev VM of this ALDER_OUT: vmctl.sh start | stop | ssh [cmd...] | sudo cmd... | shot FILE | push TAG | switch TAG | wait | blur on|off | init-from OUT | slots
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
case "${1:-}" in
  start)
    claim_slot || exit 1
    for attempt in 1 2 3 4 5; do
      # WSL: a fresh session picks up the kvm group. Elsewhere run-vm.sh is started directly.
      if command -v wsl.exe >/dev/null && [ -n "${WSL_DISTRO_NAME:-}" ]; then
        wsl.exe -d "$WSL_DISTRO_NAME" -u "$USER" -- bash -lc "ALDER_OUT='$OUT' ALDER_DISPLAY='${ALDER_DISPLAY:-}' ALDER_XRES='${ALDER_XRES:-}' ALDER_YRES='${ALDER_YRES:-}' '$VM_DIR/run-vm.sh' -device qemu-xhci -device usb-tablet" >"$OUT/qemu.log" 2>&1 &
      else
        "$VM_DIR/run-vm.sh" -device qemu-xhci -device usb-tablet >"$OUT/qemu.log" 2>&1 &
      fi
      sleep 12
      [ -n "$(vm_pid)" ] && exit 0
      echo "QEMU did not start (attempt $attempt): $(tail -1 "$OUT/qemu.log")" >&2
    done; exit 1 ;;
  # Only the QEMU whose pid file is in this VM's $OUT; another lane's VM is never touched.
  stop) pid=$(vm_pid); [ -z "$pid" ] || kill "$pid" ;;
  ssh) shift; "${SSH[@]}" "$@" ;;
  sudo) shift; "${SSH[@]}" "echo alder | sudo -S -p '' $*" ;;
  wait) for _ in $(seq 1 120); do "${SSH[@]}" true 2>/dev/null && exit 0; sleep 5; done; exit 1 ;;
  shot) echo "screendump $2 -f png" | socat - UNIX-CONNECT:"$OUT/monitor.sock" >/dev/null; sleep 1 ;;
  push) podman push -q --tls-verify=false "localhost:5000/alder:$2" ;;
  switch) "$0" sudo bootc switch "10.0.2.2:5000/alder:$2" ;;
  # Blur in the VM, which has no GPU: KWin leaves its blur effect off for a software renderer.
  # "on" loads it for this user and "off" undoes that (docs/kwin-findings.md). The shell asks once
  # per process whether KWin can blur, so its units are restarted.
  blur)
    case "${2:-}" in
      on) set=true call=loadEffect ;;
      off) set=--delete call=unloadEffect ;;
      *) echo "blur on|off" >&2; exit 2 ;;
    esac
    "${SSH[@]}" "export XDG_RUNTIME_DIR=/run/user/\$(id -u) && kwriteconfig6 --file kwinrc --group Plugins --key blurEnabled $set \
      && busctl --user call org.kde.KWin /Effects org.kde.kwin.Effects $call s blur >/dev/null \
      && systemctl --user try-restart alder-taskbar alder-launcher alder-notifyd alder-quick-settings" ;;
  # A new ALDER_OUT gets its own copy of another one's disk, firmware variables and key.
  init-from)
    src=${2:?init-from <ALDER_OUT of a VM that is installed>}
    [ -z "$(vm_pid)" ] || { echo "this VM is running" >&2; exit 1; }
    for f in alder-dev.raw vars.fd dev_key dev_key.pub; do cp --sparse=always "$src/$f" "$OUT/$f"; done ;;
  slots) for ((n = 0; n < MAX_VMS; n++)); do h=$(cat "$SLOT_DIR/$n" 2>/dev/null || true); echo "slot $n (port $((2222 + n * 10))): ${h:-free}$([ -n "$h" ] && { out_running "$h" && echo " (running)" || echo " (stopped)"; })"; done ;;
  *) sed -n 2p "$0"; exit 2 ;;
esac
