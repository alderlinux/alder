#!/usr/bin/env bash
# Drive the Plasma Login greeter through the QEMU monitor: log in as alder/alder in the session it
# preselects (Alder, unless this account chose another, #1111).
# Only needed when autologin is off (the dev overlay turns it on).
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
M="socat - UNIX-CONNECT:$OUT/monitor.sock"
k(){ echo "sendkey $1" | $M >/dev/null; sleep 0.4; }
k ret            # wake the greeter
for c in a l d e r; do k $c; done
k ret
