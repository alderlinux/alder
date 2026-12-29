#!/usr/bin/env bash
# Boot the Alder dev disk in QEMU/KVM. Needs the kvm group. Extra arguments go to QEMU.
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
cd "$OUT"
VGA="virtio-vga"
if [ -n "${ALDER_XRES:-}" ] && [ -n "${ALDER_YRES:-}" ]; then
  VGA="virtio-vga,xres=${ALDER_XRES},yres=${ALDER_YRES}"
fi
exec qemu-system-x86_64 \
  -name "$VM_NAME" -enable-kvm -machine q35 -cpu host -smp 8 -m 8G \
  -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
  -drive if=pflash,format=raw,file=vars.fd \
  -drive file=alder-dev.raw,format=raw,if=virtio,cache=unsafe \
  -device "$VGA" -display "${ALDER_DISPLAY:-gtk}" \
  -nic user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:$PORT-:22 \
  -pidfile qemu.pid -serial file:serial.log -monitor unix:monitor.sock,server,nowait \
  "$@"
