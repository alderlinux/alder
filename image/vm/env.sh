# Shared by the VM scripts. Source it; do not run it.
# ALDER_OUT holds the VM's disk, UEFI vars, monitor socket, logs and the developer's SSH key pair.
# It is under image/output/, which git ignores; nothing in it is ever committed.
VM_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO=$(cd "$VM_DIR/../.." && pwd)
OUT=${ALDER_OUT:-$REPO/image/output/vm}
mkdir -p "$OUT"
SSH_OPTS=(-i "$OUT/dev_key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=5)
SSH=(ssh "${SSH_OPTS[@]}" -p 2222 alder@127.0.0.1)
# Development key pair, made once. Only the public half goes into a dev image.
ensure_key() { [ -f "$OUT/dev_key" ] || ssh-keygen -q -t ed25519 -N '' -C alder-dev -f "$OUT/dev_key"; }
