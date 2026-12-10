#!/usr/bin/env bash
# Phase 0 A -> B -> A drill for the Alder dev image.
# Needs: dev images localhost:5000/alder:{a,b} in rootless podman (build.sh a; build.sh b, with a
# change between them), a registry on 127.0.0.1:5000 (docker container alder-dev-registry), QEMU
# with KVM and OVMF. SKIP_INSTALL=1 reuses the disk in $ALDER_OUT.
set -euo pipefail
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
build_marker() { "${SSH[@]}" cat /usr/lib/alder-build; }
start_vm() {
  # A fresh WSL session picks up the kvm group; WSL interop is occasionally flaky, so retry.
  for attempt in 1 2 3 4 5; do
    if command -v wsl.exe >/dev/null && [ -n "${WSL_DISTRO_NAME:-}" ]; then
      wsl.exe -d "$WSL_DISTRO_NAME" -u "$USER" -- bash -lc "ALDER_OUT='$OUT' '$VM_DIR/run-vm.sh'" >"$OUT/qemu.log" 2>&1 &
    else
      "$VM_DIR/run-vm.sh" >"$OUT/qemu.log" 2>&1 &
    fi
    sleep 15
    if pgrep -f '^qemu-system-x86_64 -name alder-dev' >/dev/null; then return 0; fi
    log "   QEMU did not start (attempt $attempt): $(tail -1 "$OUT/qemu.log")"
  done
  return 1
}

if [[ "${SKIP_INSTALL:-0}" != 1 ]]; then
log "1. install image A onto a fresh disk (tracking 10.0.2.2:5000/alder:dev)"
podman tag localhost:5000/alder:a localhost:5000/alder:dev
podman push -q --tls-verify=false localhost:5000/alder:dev
rm -rf "$OUT/alder-oci" "$OUT/alder-dev.raw"
podman save -q --format oci-dir -o "$OUT/alder-oci" localhost:5000/alder:a
podman save -q --format docker-archive localhost:5000/alder:a | docker load -q
truncate -s 30G "$OUT/alder-dev.raw"
cp /usr/share/OVMF/OVMF_VARS_4M.fd "$OUT/vars.fd"
docker run --rm --privileged --pid=host --security-opt label=disable \
  -v /dev:/dev -v /var/lib/containers:/var/lib/containers -v "$OUT":/output \
  localhost:5000/alder:a bootc install to-disk --via-loopback --generic-image --filesystem xfs \
  --source-imgref oci:/output/alder-oci --target-imgref 10.0.2.2:5000/alder:dev \
  --skip-fetch-check /output/alder-dev.raw >"$OUT/install.log" 2>&1
fi

log "2. boot A"
start_vm
wait_ssh
log "   running: $(build_marker)"
vm_sudo bootc status --format=humanreadable | sed 's/^/   /'

log "3. publish B as :dev and upgrade"
podman tag localhost:5000/alder:b localhost:5000/alder:dev
podman push -q --tls-verify=false localhost:5000/alder:dev
vm_sudo bootc upgrade | tail -3 | sed 's/^/   /'
vm_sudo systemctl reboot || true
sleep 20
wait_ssh
log "   running: $(build_marker)"

log "4. roll back to A"
vm_sudo bootc rollback | tail -2 | sed 's/^/   /'
vm_sudo systemctl reboot || true
sleep 20
wait_ssh
log "   running: $(build_marker)"
vm_sudo bootc status --format=humanreadable | sed 's/^/   /'
log "done; the VM is left running"
