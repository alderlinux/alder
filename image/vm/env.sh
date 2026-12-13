# Shared by the VM scripts. Source it; do not run it.
# ALDER_OUT holds the VM's disk, UEFI vars, monitor socket, logs and the developer's SSH key pair.
# It is under image/output/, which git ignores; nothing in it is ever committed.
VM_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=$(cd "$VM_DIR/../.." && pwd)
OUT=${ALDER_OUT:-$REPO/image/output/vm}
mkdir -p "$OUT"
SSH_OPTS=(-i "$OUT/dev_key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=5)
# One VM per ALDER_OUT, at most MAX_VMS at once. An ALDER_OUT holds a slot (0 to MAX_VMS-1) once it
# has started a VM: the slot is written to $OUT/slot and claimed in $SLOT_DIR, and it fixes the VM's
# name (alder-dev-<slot>) and SSH port (2222 + 10 x slot). An ALDER_OUT that never claimed one is slot 0.
MAX_VMS=3
SLOT_DIR=${ALDER_VM_SLOTS:-/tmp/alder-vm-slots-$(id -u)}
SLOT=$(cat "$OUT/slot" 2>/dev/null || echo 0)
[[ $SLOT =~ ^[0-9]+$ ]] || SLOT=0
PORT=$((2222 + SLOT * 10))
VM_NAME=alder-dev-$SLOT
SSH=(ssh "${SSH_OPTS[@]}" -p "$PORT" alder@127.0.0.1)
# Development key pair, made once. Only the public half goes into a dev image.
ensure_key() { [ -f "$OUT/dev_key" ] || ssh-keygen -q -t ed25519 -N '' -C alder-dev -f "$OUT/dev_key"; }
# The pid of this VM's QEMU: the one whose pid file is in $OUT, and only if that pid is still a QEMU
# named alder-dev. Prints nothing when this VM is not running. Other lanes' VMs are never matched.
vm_pid() {
  local pid
  pid=$(cat "$OUT/qemu.pid" 2>/dev/null) || return 0
  [[ $pid =~ ^[0-9]+$ ]] || return 0
  tr '\0' ' ' <"/proc/$pid/cmdline" 2>/dev/null | grep -q '^qemu-system-x86_64 -name alder-dev' && echo "$pid"
  return 0
}
# Whether something listens on the port of slot $1 (an older VM, or another program).
port_busy() { (exec 3<>"/dev/tcp/127.0.0.1/$((2222 + $1 * 10))") 2>/dev/null; }
# Whether the VM whose ALDER_OUT is $1 is running (its pid file names a live QEMU).
out_running() {
  local pid
  pid=$(cat "$1/qemu.pid" 2>/dev/null) || return 1
  [[ $pid =~ ^[0-9]+$ ]] || return 1
  { tr '\0' ' ' <"/proc/$pid/cmdline" | grep -q '^qemu-system-x86_64 -name alder-dev'; } 2>/dev/null
}
# Give this ALDER_OUT a slot for its VM, or refuse when all are taken. A slot is free when nobody
# holds it, or its holder's VM is not running; a held slot is kept by its holder. Prints nothing.
claim_slot() {
  mkdir -p "$SLOT_DIR"
  local n holder
  # Already mine, and nobody else took it since.
  if [ -f "$OUT/slot" ] && [ "$(cat "$SLOT_DIR/$SLOT" 2>/dev/null)" = "$OUT" ]; then return 0; fi
  for ((n = 0; n < MAX_VMS; n++)); do
    holder=$(cat "$SLOT_DIR/$n" 2>/dev/null || true)
    if [ -n "$holder" ] && [ "$holder" != "$OUT" ] && out_running "$holder"; then continue; fi
    # A VM nobody registered (started before slots existed) may still hold the port.
    if { [ -z "$holder" ] || [ "$holder" = "$OUT" ]; } && port_busy "$n" && ! out_running "$OUT"; then continue; fi
    echo "$OUT" >"$SLOT_DIR/$n"
    echo "$n" >"$OUT/slot"
    SLOT=$n; PORT=$((2222 + n * 10)); VM_NAME=alder-dev-$n
    SSH=(ssh "${SSH_OPTS[@]}" -p "$PORT" alder@127.0.0.1)
    return 0
  done
  {
    echo "All $MAX_VMS dev VMs are in use, so a fourth is not started. Holders:"
    for ((n = 0; n < MAX_VMS; n++)); do echo "  slot $n: $(cat "$SLOT_DIR/$n" 2>/dev/null || echo "(a VM nobody registered on port $((2222 + n * 10)))")"; done
    echo "Wait until a lane stops its VM (each stops only its own, with vmctl.sh stop); never stop another lane's."
  } >&2
  return 1
}
