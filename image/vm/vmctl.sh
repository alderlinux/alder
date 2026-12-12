#!/usr/bin/env bash
# Helpers for the dev VM: vmctl.sh start | stop | ssh [cmd...] | sudo cmd... | shot FILE | push TAG | switch TAG | wait
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
case "${1:-}" in
  start)
    for attempt in 1 2 3 4 5; do
      # WSL: a fresh session picks up the kvm group. Elsewhere run-vm.sh is started directly.
      if command -v wsl.exe >/dev/null && [ -n "${WSL_DISTRO_NAME:-}" ]; then
        wsl.exe -d "$WSL_DISTRO_NAME" -u "$USER" -- bash -lc "ALDER_OUT='$OUT' '$VM_DIR/run-vm.sh' -device qemu-xhci -device usb-tablet" >"$OUT/qemu.log" 2>&1 &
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
  *) sed -n 2p "$0"; exit 2 ;;
esac
