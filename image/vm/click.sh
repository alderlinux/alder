#!/usr/bin/env bash
# click.sh X Y [left|right|middle] : click at screen pixel X,Y (1280x768) via a uinput absolute pointer
# created inside the VM. (QEMU's HMP mouse_move is relative-only and the guest's pointer acceleration
# makes it unusable for pixel-exact clicks.) The tool lives in image/dev/ and is copied in on demand;
# it is never part of an image.
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
scp -q "${SSH_OPTS[@]}" -P 2222 "$REPO/image/dev/uinput-click.py" alder@127.0.0.1:/tmp/uinput-click.py
"$VM_DIR/vmctl.sh" sudo python3 /tmp/uinput-click.py "$1" "$2" 1280 768 "${3:-left}"
