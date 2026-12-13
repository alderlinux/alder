#!/usr/bin/env bash
# click.sh X Y [left|right|middle|move] : click at screen pixel X,Y (ALDER_W x ALDER_H, default 1280x768) via a uinput absolute pointer
# created inside the VM. (QEMU's HMP mouse_move is relative-only and the guest's pointer acceleration
# makes it unusable for pixel-exact clicks.) The tool lives in image/dev/ and is copied in on demand;
# it is never part of an image.
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
scp -q "${SSH_OPTS[@]}" -P "$PORT" "$REPO/image/dev/uinput-click.py" alder@127.0.0.1:/tmp/uinput-click.py
# Left-handed buttons swap left and right. Two places keep that in the guest: input.toml, and KWin's
# own memory of this click device in kcminputrc (it persists what Alder once set on the device).
if "$VM_DIR/vmctl.sh" ssh 'grep -qs "^left_handed *= *true" ~/.config/alder/input.toml || grep -qs -A1 "alder-test-pointer" ~/.config/kcminputrc | grep -q "LeftHanded=true"' 2>/dev/null; then
  echo "click.sh: the guest is left-handed (input.toml, or LeftHanded=true for alder-test-pointer in ~/.config/kcminputrc), so left and right are swapped. Remove it, or use right as the primary click." >&2
fi
"$VM_DIR/vmctl.sh" sudo python3 /tmp/uinput-click.py "$1" "$2" "${ALDER_W:-1280}" "${ALDER_H:-768}" "${3:-left}"
