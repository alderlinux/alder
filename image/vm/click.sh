#!/usr/bin/env bash
# click.sh X Y [left|right|middle|move] : click at screen pixel X,Y (ALDER_W x ALDER_H, default 1280x768) via a uinput absolute pointer
# created inside the VM. (QEMU's HMP mouse_move is relative-only and the guest's pointer acceleration
# makes it unusable for pixel-exact clicks.) The tool lives in image/dev/ and is copied in on demand;
# it is never part of an image.
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
scp -q "${SSH_OPTS[@]}" -P 2222 "$REPO/image/dev/uinput-click.py" alder@127.0.0.1:/tmp/uinput-click.py
if "$VM_DIR/vmctl.sh" ssh 'grep -qs "^left_handed *= *true" ~/.config/alder/input.toml' 2>/dev/null; then
  echo "click.sh: the guest's ~/.config/alder/input.toml has left_handed = true, so left and right are swapped. Remove it." >&2
fi
"$VM_DIR/vmctl.sh" sudo python3 /tmp/uinput-click.py "$1" "$2" "${ALDER_W:-1280}" "${ALDER_H:-768}" "${3:-left}"
